//! Funções de texto portadas do MIA_Launcher.py (normalização, busca, títulos, nomes de arquivo).
use regex::Regex;
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

/// minúsculas e sem acentos: 'Lênin' == 'lenin'.
pub fn norm(texto: &str) -> String {
    texto
        .nfkd()
        .filter(|c| !is_combining(*c))
        .collect::<String>()
        .to_lowercase()
}

/// Marcas combinantes do bloco comum (acentos do NFKD ficam em U+0300–U+036F).
fn is_combining(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// Palavras sem acento e sem pontuação: '(ou desvios)' -> ["ou", "desvios"].
pub fn tokens_busca(texto: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"[^a-z0-9]+").unwrap());
    re.split(&norm(texto))
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .collect()
}

/// Todas as palavras relevantes precisam aparecer (em qualquer ordem, ignorando
/// acento, pontuação e artigos/preposições curtas como "o", "de", "e").
pub fn casa_busca(termo: &str, texto: &str) -> bool {
    let palavras = tokens_relevantes(termo);
    if palavras.is_empty() {
        return false;
    }
    let alvo = tokens_busca(texto).join(" ");
    palavras.iter().all(|p| alvo.contains(p.as_str()))
}

fn palavra_pequena(p: &str) -> bool {
    PEQUENAS.contains(&p)
        || matches!(
            p,
            "que" | "um" | "uma" | "uns" | "umas" | "se" | "ao" | "aos" | "pelo" | "pela"
                | "pelos" | "pelas" | "num" | "numa" | "e/ou"
        )
}

/// Palavras que realmente identificam a busca: ignora artigos/preposições curtas.
/// Se a consulta só tiver palavras pequenas (ex.: "o"), devolve todas.
pub fn tokens_relevantes(texto: &str) -> Vec<String> {
    let todos = tokens_busca(texto);
    let filtrados: Vec<String> = todos
        .iter()
        .filter(|p| p.chars().count() >= 2 && !palavra_pequena(p))
        .cloned()
        .collect();
    if filtrados.is_empty() {
        todos
    } else {
        filtrados
    }
}

/// Pontua uma obra para a busca global. `None` = não casa com nenhum termo.
///
/// - casa no título (peso maior), no autor ou no ano;
/// - exige pelo menos um termo relevante;
/// - bônus para título exato / prefixo;
/// - bônus quando todos os termos aparecem, pequena penalidade por termos ausentes.
pub fn pontuar_busca(termo: &str, titulo: &str, autor: &str, ano: &str) -> Option<i32> {
    let consulta = tokens_relevantes(termo);
    if consulta.is_empty() {
        return None;
    }
    let titulo_tokens = tokens_busca(titulo).join(" ");
    let autor_tokens = tokens_busca(autor).join(" ");
    let mut pontos = 0i32;
    let mut acertos = 0usize;
    for p in &consulta {
        if titulo_tokens.contains(p.as_str()) {
            pontos += 8;
            acertos += 1;
        } else if autor_tokens.contains(p.as_str()) {
            pontos += 4;
            acertos += 1;
        } else if !ano.is_empty() && ano.contains(p.as_str()) {
            pontos += 2;
            acertos += 1;
        }
    }
    if acertos == 0 {
        return None;
    }
    // Compara sem artigos/preposições: "O Estado e a Revolução" == "estado e revolucao".
    let chave_titulo = tokens_relevantes(titulo).join(" ");
    let chave_busca = consulta.join(" ");
    if chave_titulo == chave_busca {
        pontos += 120;
    } else if chave_titulo.starts_with(&chave_busca) {
        pontos += 50;
    } else if chave_titulo.contains(&chave_busca) {
        pontos += 20;
    }
    if acertos == consulta.len() {
        pontos += 40;
    }
    pontos -= ((consulta.len() - acertos) as i32) * 12;
    Some(pontos)
}

/// Pontua uma sugestão de autocomplete contra a chave já normalizada.
/// Todos os termos da consulta precisam aparecer (em qualquer ordem):
/// 4 = frase igual, 3 = começa com, 2 = alguma palavra começa com, 1 = contém.
pub fn pontuar_sugestao(chave: &str, termo: &str) -> u8 {
    if termo.is_empty() {
        return 0;
    }
    if chave == termo {
        return 4;
    }
    let tokens: Vec<&str> = termo.split_whitespace().filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return 0;
    }
    let mut soma = 0u32;
    for t in &tokens {
        let p = if chave.starts_with(t) {
            3
        } else if chave.split(' ').any(|w| w.starts_with(t)) {
            2
        } else if chave.contains(t) {
            1
        } else {
            return 0;
        };
        soma += p;
    }
    (soma / tokens.len() as u32) as u8
}

pub fn base_dir_de(url_autor: &str) -> String {
    if url_autor.is_empty() {
        return String::new();
    }
    if url_autor.ends_with('/') {
        url_autor.to_string()
    } else {
        match url_autor.rfind('/') {
            Some(i) => format!("{}/", &url_autor[..=i]),
            None => String::new(),
        }
    }
}

/// Quando vários nomes apontam para a mesma pasta (Marx e Engels -> /marx/), usa o que casa com o nome da pasta.
pub fn nome_canonico(nomes: &[String], url: &str) -> String {
    let pasta = norm(&base_dir_de(url).trim_end_matches('/').rsplit('/').next().unwrap_or(""))
        .replace('_', " ");
    let palavras: Vec<&str> = pasta.split_whitespace().collect();
    if palavras.is_empty() {
        return nomes.first().cloned().unwrap_or_default();
    }
    for criterio_all in [true, false] {
        for n in nomes {
            let tokens_n = tokens_busca(n);
            let casa = if criterio_all {
                palavras.iter().all(|p| tokens_n.iter().any(|t| t == p))
            } else {
                palavras.iter().any(|p| tokens_n.iter().any(|t| t == p))
            };
            if casa {
                return n.clone();
            }
        }
    }
    nomes.first().cloned().unwrap_or_default()
}

pub fn eh_pdf_url(url: &str) -> bool {
    let u = url.split('#').next().unwrap_or(url).split('?').next().unwrap_or(url);
    u.to_lowercase().ends_with(".pdf")
}

pub fn eh_epub_url(url: &str) -> bool {
    let u = url.split('#').next().unwrap_or(url).split('?').next().unwrap_or(url);
    u.to_lowercase().ends_with(".epub")
}

/// Uma obra do catálogo (linha da tabela `obras`): (autor, titulo, ano, url, capa_url).
#[derive(Clone, Debug)]
pub struct Obra {
    pub autor: String,
    pub titulo: String,
    pub ano: String,
    pub url: String,
    pub capa_url: String,
}

/// 1) A mesma obra listada na página de mais de um autor (coautoria) aparece uma vez só,
///    de preferência a linha do autor escolhido.
/// 2) Esconde a versão HTML só quando existe PDF da mesma obra (mesmo título e ano).
/// Obras diferentes com o mesmo título são todas mantidas.
pub fn deduplicar_obras(rows: Vec<Obra>, autor: Option<&str>) -> Vec<Obra> {
    let mut unicas: Vec<Obra> = Vec::new();
    'outer: for r in rows {
        // mesma URL + mesmo título = mesma obra catalogada por autores diferentes (coautoria)
        let chave = (r.url.clone(), tokens_busca(&r.titulo).join(" "));
        for u in unicas.iter_mut() {
            if (u.url.clone(), tokens_busca(&u.titulo).join(" ")) == chave {
                if let Some(a) = autor {
                    if r.autor == a && u.autor != a {
                        *u = r;
                    }
                }
                continue 'outer;
            }
        }
        unicas.push(r);
    }
    let rows = unicas;

    // um link "coletanea.pdf#page=20" baixa a coletânea inteira: não substitui o texto avulso
    let mut tem_pdf = std::collections::HashSet::new();
    let mut tem_avulso = std::collections::HashSet::new();
    for r in &rows {
        let chave = (norm(&r.titulo), r.ano.clone());
        if !r.url.contains('#') {
            tem_avulso.insert(chave.clone());
            if eh_pdf_url(&r.url) {
                tem_pdf.insert(chave);
            }
        }
    }
    rows.into_iter()
        .filter(|r| {
            let chave = (norm(&r.titulo), r.ano.clone());
            if r.url.contains('#') {
                !tem_avulso.contains(&chave)
            } else {
                eh_pdf_url(&r.url) || !tem_pdf.contains(&chave)
            }
        })
        .collect()
}

// ---------------------------------------------------------------- títulos
static RE_GENERICO: OnceLock<Regex> = OnceLock::new();

fn genericos() -> &'static Regex {
    RE_GENERICO.get_or_init(|| {
        Regex::new(r"(?i)^(pdf|html?|doc|docx|epub|mobi|ver|baixar|download|texto|audiolivro|áudio|audio)$")
            .unwrap()
    })
}

/// notas que acompanham o link e não são título
pub const PREFIXOS_NOTA: [&str; 6] = [
    "em português",
    "em portugues",
    "texto e áudio",
    "texto e audio",
    "ler no",
    "baixar",
];
/// "Tradução da Avante", "Versão em PDF"... só valem como nota quando o texto é curto
pub const PREFIXOS_NOTA_CURTA: [&str; 4] = ["tradução", "traducao", "versão", "versao"];

pub const PEQUENAS: [&str; 18] = [
    "de", "do", "da", "dos", "das", "e", "a", "o", "as", "os", "em", "no", "na", "nos", "nas",
    "para", "por", "com",
];

/// Remove só o ruído: '(PDF)', '(PDF, 2 MB)', '[em português da Galiza]', '1,2 MB'.
pub fn limpar_titulo(texto: &str) -> String {
    static RE_COLCHETE: OnceLock<Regex> = OnceLock::new();
    static RE_PAREN_FMT: OnceLock<Regex> = OnceLock::new();
    static RE_TAMANHO: OnceLock<Regex> = OnceLock::new();
    static RE_ESPACOS: OnceLock<Regex> = OnceLock::new();
    static RE_BORDAS: OnceLock<Regex> = OnceLock::new();
    let t = texto.to_string();
    let t = RE_COLCHETE.get_or_init(|| Regex::new(r"\[[^\]]*\]").unwrap()).replace_all(&t, " ").to_string();
    let t = RE_PAREN_FMT
        .get_or_init(|| Regex::new(r"(?i)\(\s*(?:pdf|html?|epub|mobi|docx?)\b[^)]*\)").unwrap())
        .replace_all(&t, " ")
        .to_string();
    let t = RE_TAMANHO
        .get_or_init(|| Regex::new(r"(?i)\b\d+([.,]\d+)?\s*(kb|mb)\b").unwrap())
        .replace_all(&t, " ")
        .to_string();
    let t = t.replace("()", " ");
    let t = RE_ESPACOS.get_or_init(|| Regex::new(r"\s+").unwrap()).replace_all(&t, " ").to_string();
    RE_BORDAS
        .get_or_init(|| Regex::new(r"^[\s\-–—,|:;·]+|[\s\-–—,|:;·]+$").unwrap())
        .replace_all(&t, "")
        .to_string()
        .trim()
        .to_string()
}

pub fn eh_generico(t: &str) -> bool {
    let tl = t.trim().to_lowercase();
    if tl.is_empty() || genericos().is_match(&tl) {
        return true;
    }
    if PREFIXOS_NOTA.iter().any(|p| tl.starts_with(p)) {
        return true;
    }
    tl.chars().count() <= 45
        && PREFIXOS_NOTA_CURTA.iter().any(|p| tl.starts_with(p))
}

pub fn eh_titulo_valido(titulo: &str) -> bool {
    if titulo.is_empty() {
        return false;
    }
    static RE_PAREN: OnceLock<Regex> = OnceLock::new();
    static RE_ANO: OnceLock<Regex> = OnceLock::new();
    let t = RE_PAREN
        .get_or_init(|| Regex::new(r"[\(\)\[\]]").unwrap())
        .replace_all(titulo.trim().to_lowercase().as_str(), "")
        .trim()
        .to_string();
    let proibidos = [
        "biblioteca", "diversos", "biografia", "índice", "indice", "obras", "textos", "artigos",
        "home", "página principal", "pagina principal", "português", "portugues", "marxists",
        "arquivo", "direitos autorais", "trabalhos", "cronologia", "imagens", "fotos", "audio",
        "áudio", "vídeo", "video", "apresentação", "apresentacao", "início", "inicio", "voltar",
    ];
    if proibidos.contains(&t.as_str()) || t.chars().count() < 3 || eh_generico(&t) {
        return false;
    }
    if RE_ANO.get_or_init(|| Regex::new(r"^(18|19|20)\d{2}$").unwrap()).is_match(&t) {
        return false;
    }
    !(t.contains("índice geral") || t.contains("indice geral"))
}

pub fn titulo_de_slug(url: &str) -> String {
    static RE_EXT: OnceLock<Regex> = OnceLock::new();
    static RE_SEP: OnceLock<Regex> = OnceLock::new();
    let sem_q = url.split('?').next().unwrap_or(url).split('#').next().unwrap_or(url);
    let segmento = sem_q.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if segmento.is_empty() || segmento.eq_ignore_ascii_case("index.htm") || segmento.eq_ignore_ascii_case("index.html") {
        return String::new();
    }
    let nome = RE_EXT
        .get_or_init(|| Regex::new(r"(?i)\.(htm|html|pdf)$").unwrap())
        .replace(segmento, "")
        .to_string();
    let nome = RE_SEP.get_or_init(|| Regex::new(r"[-_]+").unwrap()).replace_all(&nome, " ").trim().to_string();
    if nome.chars().count() < 4 || nome.chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    nome.split_whitespace()
        .enumerate()
        .map(|(i, p)| {
            let pl = p.to_lowercase();
            if i == 0 || !PEQUENAS.contains(&pl.as_str()) {
                let mut c = p.chars();
                match c.next() {
                    Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                    None => String::new(),
                }
            } else {
                pl
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn remover_ano_do_titulo(t: &str) -> String {
    // Remove apenas anos que aparecem entre parênteses/colchetes, como "(1848)".
    // Anos que fazem parte da frase ("entre 1930 e 1945", "do Brasil em 1922")
    // são preservados — removê-los truncava títulos legítimos.
    static RE_ANO_PAREN: OnceLock<Regex> = OnceLock::new();
    let sem_ano = RE_ANO_PAREN
        .get_or_init(|| Regex::new(r"[\(\[\{]\s*(?:18|19|20)\d{2}\s*[\)\]\}]").unwrap())
        .replace_all(t, " ")
        .to_string();
    let sem_ano = sem_ano
        .trim_matches(|c: char| c.is_whitespace() || " -–—,|:;".contains(c))
        .to_string();
    let sem_ano = Regex::new(r"\s{2,}").unwrap().replace_all(&sem_ano, " ").to_string();
    if sem_ano.chars().count() >= 3 {
        sem_ano
    } else {
        t.to_string()
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn busca_ignora_acentos_pontuacao_e_artigos() {
        assert!(casa_busca("o estado", "O Estado e a Revolução"));
        assert!(casa_busca("revolucao", "O Estado e a Revolução"));
        assert!(casa_busca("imperialismo capitalismo", "O Imperialismo, Fase Superior do Capitalismo"));
        assert!(!casa_busca("lenin", "O Estado e a Revolução"));
    }

    #[test]
    fn busca_encontra_por_prefixo_e_substring() {
        assert!(casa_busca("revolu", "O Estado e a Revolução"));
        assert!(casa_busca("imperial", "O Imperialismo, Fase Superior do Capitalismo"));
    }

    #[test]
    fn ranking_prefere_titulo_exato_e_completo() {
        let exato = pontuar_busca("o estado e a revolucao", "O Estado e a Revolução", "Vladimir Lenin", "1917").unwrap();
        let parcial = pontuar_busca("o estado e a revolucao", "Estado", "Dicionário político", "").unwrap();
        assert!(exato > parcial);
    }

    #[test]
    fn busca_considera_autor_e_ano() {
        assert!(pontuar_busca("lenin", "Que Fazer?", "Vladimir Lenin", "1902").is_some());
        assert!(pontuar_busca("1902", "Que Fazer?", "Vladimir Lenin", "1902").is_some());
        assert!(pontuar_busca("gramsci", "Que Fazer?", "Vladimir Lenin", "1902").is_none());
    }

    #[test]
    fn tokens_relevantes_descartam_palavras_vazias() {
        assert_eq!(tokens_relevantes("O Estado e a Revolução"), vec!["estado", "revolucao"]);
        assert_eq!(tokens_relevantes("o"), vec!["o"]);
    }

    #[test]
    fn sugestao_prefere_titulo_que_comeca_com_o_termo() {
        assert_eq!(pontuar_sugestao("capital", "capital"), 4);
        assert_eq!(pontuar_sugestao("capital monopolista", "capital"), 3);
        assert_eq!(pontuar_sugestao("o grande capital", "capital"), 2);
        assert_eq!(pontuar_sugestao("acumulacao de capital", "capital"), 2);
        assert_eq!(pontuar_sugestao("capitalismo", "capital"), 3);
        assert_eq!(pontuar_sugestao("mercado", "capital"), 0);
        // todos os termos, em qualquer ordem ("Karl Marx" acha "marx karl")
        assert!(pontuar_sugestao("marx karl", "karl marx") > 0);
        assert_eq!(pontuar_sugestao("capital monopolista", "capital financeiro"), 0);
    }

    #[test]
    fn titulo_classico_com_artigo_conta_como_exato() {
        let capital = pontuar_busca("capital", "O Capital", "Karl Marx", "1867").unwrap();
        let capitalismo = pontuar_busca("capital", "Capitalismo e Socialismo", "Maurice Brinton", "1968").unwrap();
        assert!(capital > capitalismo, "obra exata deve vir antes: {capital} vs {capitalismo}");
        let estado = pontuar_busca("o estado e a revolucao", "O Estado e a Revolução", "Vladimir Lenin", "1917").unwrap();
        let parcial = pontuar_busca("o estado e a revolucao", "Estado", "Dicionário político", "").unwrap();
        assert!(estado > parcial);
    }

    #[test]
    fn nao_trunca_anos_no_meio_do_titulo() {
        // anos entre parênteses são ruído de índice e saem
        assert_eq!(remover_ano_do_titulo("O Capital (1867)"), "O Capital");
        // anos que fazem parte da frase ficam
        assert_eq!(
            remover_ano_do_titulo("O Partido Comunista do Brasil em 1922"),
            "O Partido Comunista do Brasil em 1922"
        );
        assert_eq!(
            remover_ano_do_titulo("O cinema brasileiro entre 1930 e 1945"),
            "O cinema brasileiro entre 1930 e 1945"
        );
    }
}
