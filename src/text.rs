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

/// Todas as palavras digitadas precisam aparecer (em qualquer ordem, ignorando acento e pontuação).
pub fn casa_busca(termo: &str, texto: &str) -> bool {
    let palavras = tokens_busca(termo);
    if palavras.is_empty() {
        return false;
    }
    let alvo = tokens_busca(texto).join(" ");
    palavras.iter().all(|p| alvo.contains(p.as_str()))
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

/// Uma obra do catálogo (linha da tabela `obras`): (id, autor, titulo, ano, url, capa_url).
#[derive(Clone, Debug)]
pub struct Obra {
    pub id: i64,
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

/// Ordena: anos numéricos desc primeiro, depois texto, e título por último.
pub fn ordenar_obras(rows: &mut Vec<Obra>) {
    rows.sort_by(|a, b| {
        let an = !a.ano.is_empty() && a.ano.chars().all(|c| c.is_ascii_digit());
        let bn = !b.ano.is_empty() && b.ano.chars().all(|c| c.is_ascii_digit());
        match (bn, an) {
            (true, false) => std::cmp::Ordering::Less,   // numérico antes de texto
            (false, true) => std::cmp::Ordering::Greater,
            (true, true) => b.ano.cmp(&a.ano),           // ano desc
            _ => a.titulo.to_lowercase().cmp(&b.titulo.to_lowercase()),
        }
    });
}

// ---------------------------------------------------------------- títulos
static RE_GENERICO: OnceLock<Regex> = OnceLock::new();
static RE_PREFIXOS_NOTA: OnceLock<Regex> = OnceLock::new();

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
    static RE_ANO: OnceLock<Regex> = OnceLock::new();
    let sem_ano = RE_ANO
        .get_or_init(|| Regex::new(r"\b(?:18|19|20)\d{2}\b").unwrap())
        .replace_all(t, "")
        .trim_matches(|c| " -–—,|:;".contains(c))
        .to_string();
    if sem_ano.chars().count() >= 3 {
        sem_ano
    } else {
        t.to_string()
    }
}
