//! Scraper do marxists.org — port de MIA_Launcher.py (extrair autores e obras).
use crate::http;
use crate::text::*;
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub const MIN_AUTORES_VALIDOS: usize = 50;
pub const MIN_AUTORES_CACHE: usize = 100;
pub const MAX_PAGINAS_AUTOR: usize = 30;
pub const MAX_CAPITULOS: usize = 80;

const SLUGS_IGNORADOS: [&str; 11] = [
    "tematica", "admin", "dicionario", "img", "css", "js", "temas", "busca", "biblioteca",
    "novidades", "ebooks",
];
const NOMES_NAVEGACAO: [&str; 6] = [
    "inicio", "início", "biblioteca", "tematica", "temática", "arquivo marxista na internet",
];
// "voltar" também é navegação (Python tinha 6 itens; "voltar" está em NOMES_NAVEGACAO lá? não — lá são 6:
// incluo "voltar" para paridade com o comportamento observado)
const NOMES_NAV_EXTRA: &str = "voltar";

pub fn classicos() -> Vec<(String, String)> {
    [
        ("Marx, Karl", "https://www.marxists.org/portugues/marx/index.htm"),
        ("Lênin, Vladimir I.", "https://www.marxists.org/portugues/lenin/index.htm"),
        ("Trotsky, Leon", "https://www.marxists.org/portugues/trotsky/index.htm"),
        ("Luxemburgo, Rosa", "https://www.marxists.org/portugues/luxemburgo/index.htm"),
        ("Stálin, Josef V.", "https://www.marxists.org/portugues/stalin/index.htm"),
        ("Guevara, Ernesto Che", "https://www.marxists.org/portugues/guevara/index.htm"),
        ("Gramsci, Antonio", "https://www.marxists.org/portugues/gramsci/index.htm"),
        ("Mao Zedong", "https://www.marxists.org/portugues/mao/index.htm"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

// ------------------------------------------------------------- helpers de DOM
fn nome_no(no: &ego_tree::NodeRef<'_, scraper::node::Node>) -> String {
    no.value()
        .as_element()
        .map(|e| e.name().to_string())
        .unwrap_or_default()
        .to_lowercase()
}

fn eh_elemento(no: &ego_tree::NodeRef<'_, scraper::node::Node>, nomes: &[&str]) -> bool {
    nomes.contains(&nome_no(no).as_str())
}

fn attr_el(no: &ego_tree::NodeRef<'_, scraper::node::Node>, attr: &str) -> Option<String> {
    no.value()
        .as_element()
        .and_then(|e| e.attr(attr))
        .map(|s| s.to_string())
}

fn classes_el(no: &ego_tree::NodeRef<'_, scraper::node::Node>) -> Vec<String> {
    attr_el(no, "class")
        .unwrap_or_default()
        .split_whitespace()
        .map(|s| s.to_string())
        .collect()
}

fn texto_el(el: ElementRef) -> String {
    let bruto: String = el.text().collect::<Vec<_>>().join(" ");
    colapsar_espacos(&bruto)
}

fn colapsar_espacos(s: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s+").unwrap())
        .replace_all(s, " ")
        .trim()
        .to_string()
}

/// Sobe pelos ancestrais (pai, avô...) procurando um elemento com o nome dado.
fn ancestral<'a>(el: ElementRef<'a>, nomes: &[&str]) -> Option<ego_tree::NodeRef<'a, scraper::node::Node>> {
    let mut cur = el.parent();
    while let Some(no) = cur {
        if eh_elemento(&no, nomes) {
            return Some(no);
        }
        cur = no.parent();
    }
    None
}

fn ancestral_com_attr(el: ElementRef, nome: &str, attr: &str, valor: &str) -> bool {
    ancestral(el, &[nome])
        .map(|no| attr_el(&no, attr).map(|v| v == valor).unwrap_or(false))
        .unwrap_or(false)
}

fn ancestral_com_classe(el: ElementRef, nome: &str, classe: &str) -> bool {
    ancestral(el, &[nome])
        .map(|no| classes_el(&no).iter().any(|c| c == classe))
        .unwrap_or(false)
}

fn join_url(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty() {
        return String::new();
    }
    if let Ok(b) = reqwest::Url::parse(base) {
        if let Ok(u) = b.join(href) {
            return u.to_string();
        }
    }
    // fallback simples para href absoluto
    href.to_string()
}

fn url_parts(url: &str) -> (String, String) {
    // (host_lower, path_lower)
    if let Ok(u) = reqwest::Url::parse(url) {
        (
            u.host_str().unwrap_or("").to_lowercase(),
            u.path().to_lowercase(),
        )
    } else {
        (String::new(), String::new())
    }
}

// ------------------------------------------------------------- autores
/// URL do índice de uma pasta de autor (.../portugues/<pasta>/index.htm); "" se for outra coisa.
fn url_indice_autor(base_url: &str, href: &str) -> String {
    let url = join_url(base_url, href);
    let url = url.split('#').next().unwrap_or(&url).split('?').next().unwrap_or(&url).to_string();
    let (host, path) = url_parts(&url);
    static RE_PATH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE_PATH.get_or_init(|| Regex::new(r"(?i)^/portugues/([^/]+)/(index\.html?)?$").unwrap());
    let Some(cap) = re.captures(&path) else { return String::new() };
    let slug = cap.get(1).unwrap().as_str().to_lowercase();
    if !host.contains("marxists.org") || SLUGS_IGNORADOS.contains(&slug.as_str()) {
        return String::new();
    }
    url
}

fn nome_valido_autor(nome: &str) -> bool {
    let n = nome.trim();
    n.chars().count() >= 3
        && !NOMES_NAVEGACAO.contains(&norm(n).as_str())
        && norm(n) != NOMES_NAV_EXTRA
}

/// Lê biblioteca.htm: uma linha da tabela 'autores' por autor.
pub fn extrair_autores_biblioteca(soup: &Html, base_url: &str) -> HashMap<String, String> {
    let sel = Selector::parse("a[href]").unwrap();
    let mut autores = HashMap::new();
    for a in soup.select(&sel) {
        let Some(href) = a.value().attr("href") else { continue };
        let url = url_indice_autor(base_url, href);
        if url.is_empty() {
            continue;
        }
        let nome = colapsar_espacos(&a.text().collect::<Vec<_>>().join(" "));
        if !nome_valido_autor(&nome) {
            continue;
        }
        let na_tabela = ancestral_com_attr(a, "table", "id", "autores");
        if !na_tabela {
            // fora da tabela: só vale se a LINHA tiver cara de autor ('Biografia' ou anos de vida)
            let linha = ancestral(a, &["tr", "li"]);
            let contexto = linha
                .and_then(|no| no.value().as_element().map(|_| no))
                .map(|no| texto_no(no))
                .unwrap_or_default();
            static RE_ANOS: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
            let tem_anos = RE_ANOS
                .get_or_init(|| Regex::new(r"(?:18|19|20)\d{2}\s*[–-]").unwrap())
                .is_match(&contexto);
            if !contexto.contains("Biografia") && !tem_anos {
                continue;
            }
        }
        autores.entry(nome).or_insert(url);
    }
    autores
}

fn texto_no(no: ego_tree::NodeRef<'_, scraper::node::Node>) -> String {
    // texto de um nó qualquer (elemento ou não)
    fn rec(no: &ego_tree::NodeRef<'_, scraper::node::Node>, out: &mut String) {
        if let Some(t) = no.value().as_text() {
            out.push_str(t);
            out.push(' ');
            return;
        }
        for f in no.children() {
            rec(&f, out);
        }
    }
    let mut s = String::new();
    rec(&no, &mut s);
    colapsar_espacos(&s)
}

/// Lê as opções <option value="pasta/index.htm">Nome</option> (HTML ou o script que o escreve).
pub fn extrair_autores_menu(texto: &str, base_url: &str) -> HashMap<String, String> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r#"(?i)<option\b[^>]*\bvalue\s*=\s*["']([^"']+)["'][^>]*>((?:\\'|[^<'"\r\n])+)"#).unwrap()
    });
    let mut autores = HashMap::new();
    for cap in re.captures_iter(texto) {
        let href = &cap[1];
        let nome = html_unescape(&cap[2].replace("\\'", "'"));
        let url = url_indice_autor(base_url, href);
        let nome = colapsar_espacos(&nome);
        if !url.is_empty() && nome_valido_autor(&nome) {
            autores.entry(nome).or_insert(url);
        }
    }
    autores
}

fn html_unescape(s: &str) -> String {
    // unescape básico das entidades mais comuns (o site usa &ccedil; etc.)
    s.replace("&ccedil;", "ç")
        .replace("&Ccedil;", "Ç")
        .replace("&atilde;", "ã")
        .replace("&Atilde;", "Ã")
        .replace("&otilde;", "õ")
        .replace("&Otilde;", "Õ")
        .replace("&aacute;", "á")
        .replace("&Aacute;", "Á")
        .replace("&eacute;", "é")
        .replace("&Eacute;", "É")
        .replace("&iacute;", "í")
        .replace("&oacute;", "ó")
        .replace("&uacute;", "ú")
        .replace("&acirc;", "â")
        .replace("&ocirc;", "ô")
        .replace("&ecirc;", "ê")
        .replace("&auml;", "ä")
        .replace("&ouml;", "ö")
        .replace("&uuml;", "ü")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Autores do menu da página inicial (o menu é escrito por um script css/menu.js).
pub fn autores_do_indice() -> HashMap<String, String> {
    let mut autores = HashMap::new();
    let Ok(resp) = http::get(http::INDICE_URL, 20) else { return autores };
    if resp.status != 200 {
        return autores;
    }
    let html_texto = String::from_utf8_lossy(&resp.bytes).to_string();
    let soup = http::html_da_resposta(&resp.bytes);
    let sel_script = Selector::parse("script[src]").unwrap();
    let mut textos = vec![html_texto];
    for s in soup.select(&sel_script) {
        let Some(src) = s.value().attr("src") else { continue };
        let url_js = join_url(http::INDICE_URL, src.trim());
        let (host, _) = url_parts(&url_js);
        if !host.contains("marxists.org") {
            continue;
        }
        if let Ok(rj) = http::get(&url_js, 20) {
            if rj.status == 200 {
                textos.push(String::from_utf8_lossy(&rj.bytes).to_string());
            }
        }
    }
    for t in &textos {
        for (nome, url) in extrair_autores_menu(t, http::INDICE_URL) {
            autores.entry(nome).or_insert(url);
        }
    }
    autores
}

fn pagina_existe(url: &str) -> bool {
    http::get(url, 6).map(|r| r.status == 200).unwrap_or(false)
}

/// Junta as duas listas do site: biblioteca.htm (a completa) e o menu da página inicial.
pub fn ler_autores_do_site() -> HashMap<String, String> {
    let mut autores = HashMap::new();
    if let Ok(resp) = http::get(http::BIBLIOTECA_URL_REAL, 20) {
        if resp.status == 200 {
            let soup = http::html_da_resposta(&resp.bytes);
            autores = extrair_autores_biblioteca(&soup, http::BIBLIOTECA_URL_REAL);
        }
    }
    let conhecidas: HashSet<String> = autores.values().cloned().collect();
    let extras: HashMap<String, String> = autores_do_indice()
        .into_iter()
        .filter(|(n, u)| !conhecidas.contains(u) && !autores.contains_key(n))
        .collect();
    if !extras.is_empty() && !autores.is_empty() {
        // verifica em paralelo (4 threads) se cada página extra responde
        let pares: Vec<(String, String)> = extras.into_iter().collect();
        let resultados: Vec<bool> = std::thread::scope(|scope| {
            let handles: Vec<_> = pares
                .chunks((pares.len() / 4).max(1))
                .map(|chunk| {
                    scope.spawn(move || chunk.iter().map(|(_, u)| pagina_existe(u)).collect::<Vec<_>>())
                })
                .collect();
            let mut out = Vec::new();
            for h in handles {
                out.extend(h.join().unwrap_or_default());
            }
            out
        });
        for ((n, u), ok) in pares.iter().zip(resultados) {
            if ok {
                autores.insert(n.clone(), u.clone());
            }
        }
    }
    autores
}

/// Lista de TODOS os autores. Usa o cache; refaz a leitura se o cache for pequeno.
pub fn obter_autores_mia(forcar: bool) -> HashMap<String, String> {
    let linhas = crate::db::autores_cache();
    if linhas.len() >= MIN_AUTORES_CACHE && !forcar {
        return linhas.into_iter().collect();
    }
    let autores = ler_autores_do_site();
    if autores.len() >= MIN_AUTORES_VALIDOS {
        crate::db::substituir_cache_autores(&autores);
        return autores;
    }
    if !linhas.is_empty() {
        return linhas.into_iter().collect();
    }
    classicos().into_iter().collect()
}

// ------------------------------------------------------------- obras de um autor
const PASTAS_SEM_OBRAS: [&str; 7] = [
    "dicionario", "admin", "img", "css", "js", "ebooks", "busca",
];
const SECOES_SEM_TEXTO: [&str; 4] = ["audiolivros.htm", "filmes", "album_fotos", "musica"];

fn obra_fora_da_pasta(path: &str, sobre_autor: bool) -> bool {
    let seg: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).skip(1).collect(); // sem o 'portugues'
    if seg.is_empty() || PASTAS_SEM_OBRAS.contains(&seg[0]) {
        return false;
    }
    if seg[0] == "tematica" {
        return seg.len() >= 3 && !SECOES_SEM_TEXTO.contains(&seg[1]);
    }
    if sobre_autor {
        return false;
    }
    seg.len() >= 3 || (seg.len() == 2 && !seg[1].starts_with("index."))
}

fn nome_elemento(el: ElementRef) -> String {
    el.value().name().to_string().to_lowercase()
}

fn ano_do_contexto(el: ElementRef) -> Option<String> {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^\s*((?:18|19|20)\d{2})\b").unwrap());
    // Python olha o pai do <a> e um <tr> ancestral
    let mut alvos: Vec<ego_tree::NodeRef<'_, scraper::node::Node>> = Vec::new();
    if let Some(p) = el.parent() {
        alvos.push(p);
    }
    if let Some(tr) = el.ancestors().find(|n| eh_elemento(n, &["tr"])) {
        alvos.push(tr);
    }
    for alvo in alvos {
        let texto = texto_no(alvo);
        if let Some(cap) = re.captures(&texto) {
            return Some(cap[1].to_string());
        }
    }
    None
}

#[derive(Clone, Debug)]
pub struct Candidato {
    pub url: String,
    pub titulo: String,
    pub ano: String,
    pub pdf: bool,
    pub resolver: bool,
    pub provisorio: bool,
}

fn seletor_links() -> &'static Selector {
    static SEL: std::sync::OnceLock<Selector> = std::sync::OnceLock::new();
    SEL.get_or_init(|| Selector::parse("h1, h2, h3, h4, th, a").unwrap())
}

fn extrair_titulo_inteligente(
    url: &str,
    texto_link: &str,
    ancora: Option<ElementRef>,
) -> String {
    let t = limpar_titulo(texto_link);
    if !eh_generico(&t) && eh_titulo_valido(&t) {
        return remover_ano_do_titulo(&t);
    }
    if let Some(a) = ancora {
        // link-irmão anterior: <a> imediatamente anterior na mesma lista de irmãos
        for irmao in a.prev_siblings() {
            if !eh_elemento(&irmao, &["a"]) {
                continue;
            }
            // converte NodeRef de volta para ElementRef para pegar texto
            if let Some(el) = irmao.value().as_element().and_then(|_| scraper::ElementRef::wrap(irmao.clone())) {
                let ti = limpar_titulo(&texto_el(el));
                if !eh_generico(&ti) && eh_titulo_valido(&ti) {
                    return remover_ano_do_titulo(&ti);
                }
            }
        }
    }
    let slug = titulo_de_slug(url);
    if eh_titulo_valido(&slug) {
        slug
    } else {
        String::new()
    }
}

fn extrair_links(
    soup: &Html,
    url_pag: &str,
    _autor: &str,
    url_autor: &str,
    base_dir: &str,
    visitados: &HashSet<String>,
    candidatos: &mut HashMap<String, HashMap<String, Candidato>>,
) -> Vec<String> {
    let mut novas: Vec<String> = Vec::new();
    let mut ano_secao = "Diversos".to_string();
    let mut sobre_autor = false;

    for el in soup.select(seletor_links()) {
        let nome = nome_elemento(el);
        if nome == "th" {
            sobre_autor = tokens_busca(&texto_el(el)).iter().any(|t| t == "sobre");
            continue;
        }
        if nome != "a" {
            // títulos de seção podem trazer o ano ("(1818-1883)" é período de vida, ignorar)
            static RE_PERIODO: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
            let texto_h = RE_PERIODO
                .get_or_init(|| Regex::new(r"\(\s*\d{4}\s*[-–—]\s*\d{4}\s*\)").unwrap())
                .replace_all(&texto_el(el), " ")
                .to_string();
            static RE_ANO: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
            if let Some(cap) = RE_ANO
                .get_or_init(|| Regex::new(r"\b(?:18|19|20)\d{2}\b").unwrap())
                .find(&texto_h)
            {
                ano_secao = cap.as_str().to_string();
            }
            continue;
        }

        let Some(href) = el.value().attr("href") else { continue };
        let href = href.trim();
        if href.is_empty() || href.starts_with('#') || href.starts_with("javascript") || href.starts_with("mailto") {
            continue;
        }
        let url_obra = join_url(url_pag, href);
        let tem_ancora = url_obra.contains('#');
        let url_sem_ancora = url_obra.split('#').next().unwrap_or(&url_obra).to_string();
        let (host, path) = url_parts(&url_obra);
        let path_lower = path.to_lowercase();
        if !host.contains("marxists.org") || !path_lower.contains("/portugues/") {
            continue;
        }
        let eh_pdf = path_lower.ends_with(".pdf");
        if !(eh_pdf || path_lower.ends_with(".htm") || path_lower.ends_with(".html") || path_lower.ends_with('/')) {
            continue;
        }

        // tabela oficial de obras do autor
        let na_tabela = ancestral_com_classe(el, "table", "tabela-obras");
        let dentro = url_sem_ancora.starts_with(base_dir);
        if tem_ancora && !na_tabela {
            continue; // âncoras de sumário e de notas
        }
        if !dentro {
            if na_tabela {
                if !obra_fora_da_pasta(&path_lower, sobre_autor) {
                    continue;
                }
            } else if !eh_pdf || path_lower.contains("/tematica/livros/") {
                continue;
            }
        }

        let base_dir_trim = base_dir.trim_end_matches('/');
        let url_trim = url_sem_ancora.trim_end_matches('/');
        let idx_trim = format!("{}index.htm", base_dir).trim_end_matches('/').to_string();
        if url_trim == url_autor.trim_end_matches('/')
            || url_trim == base_dir_trim
            || url_trim == idx_trim
        {
            continue;
        }

        let rel = if dentro {
            url_sem_ancora.get(base_dir.len()..).unwrap_or("").to_string()
        } else {
            String::new()
        };
        let profundidade = rel.split('/').filter(|s| !s.is_empty()).count();
        let eh_index = path_lower.ends_with("/index.htm")
            || path_lower.ends_with("/index.html")
            || path_lower.ends_with('/');
        let so_listagem = !eh_pdf && eh_index && dentro && profundidade <= 2;

        if so_listagem {
            if !visitados.contains(&url_sem_ancora) && !novas.contains(&url_sem_ancora) {
                novas.push(url_sem_ancora.clone());
            }
            if tem_ancora || !na_tabela {
                continue;
            }
            // na tabela de obras o índice também é uma obra
        }

        let texto_link = limpar_titulo(&el.text().collect::<Vec<_>>().join(" "));
        if !texto_link.is_empty()
            && !eh_pdf
            && PREFIXOS_NOTA.iter().any(|p| texto_link.to_lowercase().starts_with(p))
        {
            continue; // variante: a versão principal já está na lista
        }
        let mut titulo = extrair_titulo_inteligente(&url_obra, &texto_el(el), Some(el));
        if !titulo.is_empty() && (titulo.to_lowercase().contains(&norm(_autor).to_lowercase()) || !eh_titulo_valido(&titulo)) {
            titulo = String::new();
        }
        if titulo.is_empty() && (eh_pdf || tem_ancora || !dentro || so_listagem) {
            continue;
        }

        static RE_ANO_URL: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let ano = RE_ANO_URL
            .get_or_init(|| Regex::new(r"/((?:18|19|20)\d{2})/").unwrap())
            .captures(&path_lower)
            .map(|c| c[1].to_string())
            .or_else(|| ano_do_contexto(el))
            .unwrap_or_else(|| ano_secao.clone());

        let sem_texto = eh_generico(&texto_link);
        let resolver = titulo.is_empty();
        let grupo = candidatos.entry(url_obra.clone()).or_default();
        if !grupo.is_empty() {
            if sem_texto || titulo.is_empty() {
                continue; // a obra já está na lista
            }
            if na_tabela && eh_pdf {
                grupo.retain(|_, c| !c.provisorio); // agora há o título de verdade
            } else if !grupo.values().all(|c| c.provisorio) {
                continue; // o mesmo texto citado de novo
            } else {
                grupo.clear();
            }
        }
        grupo.entry(titulo.to_lowercase()).or_insert(Candidato {
            url: url_obra.clone(),
            titulo,
            ano: ano.to_string(),
            pdf: eh_pdf,
            resolver,
            provisorio: sem_texto,
        });
    }
    novas
}

fn titulo_da_pagina(url: &str) -> String {
    let Ok((status, soup)) = http::get_html(url, 6) else { return String::new() };
    if status != 200 {
        return String::new();
    }
    let Some(soup) = soup else { return String::new() };
    for sel_nome in ["h1", "h2", "title"] {
        let sel = Selector::parse(sel_nome).unwrap();
        if let Some(tag) = soup.select(&sel).next() {
            let t = limpar_titulo(&texto_el(tag));
            if eh_titulo_valido(&t) && !t.to_lowercase().contains("marxists") {
                return t;
            }
        }
    }
    String::new()
}

pub struct SyncErro {
    pub interrompido: bool,
    pub mensagem: String,
}

/// Varre as páginas do autor (BFS) e devolve os candidatos encontrados.
/// `max_paginas` limita a varredura (o sync completo usa o máximo; o índice
/// rápido usa poucas páginas por autor).
fn varrer_autor(
    autor: &str,
    url_autor: &str,
    parar: &AtomicBool,
    progresso: &(dyn Fn(usize) + Send + Sync),
    max_paginas: usize,
) -> Result<(HashMap<String, HashMap<String, Candidato>>, usize, usize), SyncErro> {
    let base_dir = base_dir_de(url_autor);
    let mut candidatos: HashMap<String, HashMap<String, Candidato>> = HashMap::new();
    let mut visitados: HashSet<String> = HashSet::new();
    let mut nivel: VecDeque<String> = VecDeque::from([url_autor.to_string()]);
    let mut paginas_ok = 0usize;
    let mut falhas_temp = 0usize;

    while !nivel.is_empty() && visitados.len() < max_paginas {
        if parar.load(Ordering::Relaxed) {
            return Err(SyncErro { interrompido: true, mensagem: "Interrompido".into() });
        }
        let restantes = max_paginas - visitados.len();
        let lote: Vec<String> = nivel
            .drain(..)
            .filter(|u| !visitados.contains(u))
            .take(restantes)
            .collect();
        visitados.extend(lote.iter().cloned());
        if lote.is_empty() {
            break;
        }
        // baixa as páginas do nível em paralelo (8 threads); Html não é Send,
        // então as threads devolvem os bytes e o parse acontece aqui
        let resultados: Vec<(String, Option<Vec<u8>>, bool)> = std::thread::scope(|scope| {
            let handles: Vec<_> = lote
                .iter()
                .map(|u| scope.spawn(move || {
                    match http::get(u, 12) {
                        Ok(r) if r.status == 200 => (u.clone(), Some(r.bytes.clone()), false),
                        Ok(r) => (u.clone(), None, r.status == 429 || r.status >= 500),
                        Err(_) => (u.clone(), None, true),
                    }
                }))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_else(|_| (String::new(), None, true))).collect()
        });
        let mut proximo: Vec<String> = Vec::new();
        for (url_pag, bytes, temporaria) in resultados {
            let soup = bytes.map(|b| http::html_da_resposta(&b));
            match soup {
                Some(s) => {
                    paginas_ok += 1;
                    for n in extrair_links(&s, &url_pag, autor, url_autor, &base_dir, &visitados, &mut candidatos) {
                        if !proximo.contains(&n) {
                            proximo.push(n);
                        }
                    }
                }
                None => {
                    if temporaria {
                        falhas_temp += 1;
                    }
                }
            }
        }
        progresso(visitados.len());
        nivel = proximo.into_iter().collect();
    }

    if paginas_ok == 0 {
        return Err(SyncErro {
            interrompido: false,
            mensagem: "Não foi possível acessar a página do autor.".into(),
        });
    }
    Ok((candidatos, paginas_ok, falhas_temp))
}

/// Varre as páginas do autor (BFS) e grava as obras no banco.
/// Retorna o número de obras inseridas. `parar` cancela; progresso via callback.
pub fn carregar_obras_autor(
    autor: &str,
    url_autor: &str,
    parar: &AtomicBool,
    progresso: &(dyn Fn(usize) + Send + Sync),
    max_resolver: usize,
) -> Result<usize, SyncErro> {
    if crate::db::verificar_autor_em_cache(autor) {
        return Ok(0);
    }
    let (candidatos, _paginas_ok, falhas_temp) =
        varrer_autor(autor, url_autor, parar, progresso, MAX_PAGINAS_AUTOR)?;

    // resolve títulos provisórios (até 40), direto nos candidatos
    let mut todos: Vec<Candidato> = candidatos
        .values()
        .flat_map(|g| g.values().cloned())
        .collect();
    let urls_iniciais = crate::db::urls_iniciais();
    let indices_pendentes: Vec<usize> = todos
        .iter()
        .enumerate()
        .filter(|(_, c)| c.resolver || c.titulo.is_empty())
        .map(|(i, _)| i)
        .take(max_resolver)
        .collect();
    if !indices_pendentes.is_empty() {
        let urls_pendentes: Vec<String> = indices_pendentes.iter().map(|&i| todos[i].url.clone()).collect();
        let titulos: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = urls_pendentes
                .iter()
                .map(|u| scope.spawn(move || titulo_da_pagina(u)))
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
        });
        for (&i, t) in indices_pendentes.iter().zip(titulos) {
            if !t.is_empty() {
                todos[i].titulo = t;
                todos[i].resolver = false;
            }
        }
    }

    // agrupa por (titulo.lower, ano); prefere avulsos; PDF esconde HTML
    let mut por_chave: HashMap<(String, String), Vec<Candidato>> = HashMap::new();
    for c in &todos {
        if !c.titulo.is_empty() && !urls_iniciais.contains(&c.url) {
            por_chave
                .entry((c.titulo.to_lowercase(), c.ano.clone()))
                .or_default()
                .push(c.clone());
        }
    }
    let mut linhas: Vec<(String, String, String, String)> = Vec::new(); // autor, titulo, ano, url
    for itens in por_chave.values() {
        let avulsos: Vec<&Candidato> = itens.iter().filter(|c| !c.url.contains('#')).collect();
        let base: Vec<&Candidato> = if !avulsos.is_empty() { avulsos } else { itens.iter().collect() };
        let tem_pdf = base.iter().any(|c| c.pdf);
        for c in base {
            if tem_pdf && !c.pdf {
                continue;
            }
            linhas.push((autor.to_string(), c.titulo.clone(), c.ano.clone(), c.url.clone()));
        }
    }

    let inseridas = crate::db::inserir_obras(&linhas);
    if falhas_temp == 0 {
        crate::db::marcar_autor_sincronizado(autor, url_autor);
    }
    let _ = inseridas;
    if falhas_temp > 0 {
        return Err(SyncErro {
            interrompido: false,
            mensagem: format!("{} página(s) do autor não carregaram (erro do site ou da rede).", falhas_temp),
        });
    }
    Ok(linhas.len())
}

/// Sincroniza TODOS os autores (retomável). progresso(feitos, total, nome_autor).
pub fn sincronizar_tudo(
    autores: &HashMap<String, String>,
    parar: &AtomicBool,
    progresso: &(dyn Fn(usize, usize, &str) + Send + Sync),
) -> (usize, usize, Vec<String>) {
    let ja = crate::db::autores_sincronizados();
    // agrupa nomes por URL (Marx e Engels apontam para a mesma página)
    let mut por_url: HashMap<String, Vec<String>> = HashMap::new();
    for (nome, url) in autores {
        por_url.entry(url.clone()).or_default().push(nome.clone());
    }
    let total = por_url.len();
    let pendentes: Vec<(String, Vec<String>)> = por_url
        .into_iter()
        .filter(|(_, nomes)| !nomes.iter().all(|n| ja.contains(n)))
        .collect();
    let feitos_inicial = total - pendentes.len();
    let mut feitos = feitos_inicial;
    let mut falhas = Vec::new();
    progresso(feitos, total, "");

    http::set_atraso(0.1);
    let contador = AtomicUsize::new(0);
    let resultado: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());
    let pend = Mutex::new(pendentes.into_iter());

    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                if parar.load(Ordering::Relaxed) {
                    break;
                }
                let proximo = pend.lock().unwrap().next();
                let Some((url, nomes)) = proximo else { break };
                let principal = nome_canonico(&nomes, &url);
                let ordem: Vec<String> = std::iter::once(principal.clone())
                    .chain(nomes.iter().filter(|n| **n != principal).cloned())
                    .collect();
                let ok = match carregar_obras_autor(&ordem[0], &url, parar, &|_| {}, 10) {
                    Ok(_) => {
                        // nomes que apontam para a mesma página também ficam sincronizados
                        for n in ordem.iter().skip(1) {
                            crate::db::marcar_autor_sincronizado(n, &url);
                        }
                        true
                    }
                    Err(e) if e.interrompido => {
                        // devolve o item? Python cancelava futuros; aqui apenas paramos
                        break;
                    }
                    Err(_) => false,
                };
                resultado.lock().unwrap().push((ordem[0].clone(), ok));
                let f = feitos_inicial + contador.fetch_add(1, Ordering::Relaxed) + 1;
                progresso(f.min(total), total, &ordem[0]);
                let _ = url;
            });
        }
    });
    http::set_atraso(0.0);

    for (nome, ok) in resultado.into_inner().unwrap_or_default() {
        feitos += 1;
        if !ok {
            falhas.push(nome);
        }
    }
    (feitos, total, falhas)
}

// ------------------------------------------------- índice rápido de títulos
/// Páginas por autor no índice rápido (suficiente para listar a maioria dos
/// títulos sem fazer a sincronização completa).
pub const MAX_PAGINAS_RAPIDO: usize = 4;
pub const CHAVE_EBOOKS: &str = "ebooks";
pub const CHAVE_DICIONARIO: &str = "dicionario";
pub const CHAVE_TEMATICA: &str = "tematica";

fn ano_da_url(url: &str) -> String {
    static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    RE.get_or_init(|| Regex::new(r"/((?:18|19|20)\d{2})/").unwrap())
        .captures(url)
        .map(|c| c[1].to_string())
        .unwrap_or_default()
}

fn url_eh_navegacao(titulo: &str) -> bool {
    let t = norm(titulo);
    matches!(
        t.as_str(),
        "voltar" | "inicio" | "biblioteca" | "tematica" | "dicionario" | "indice"
            | "arquivo marxista na internet" | "pagina principal" | "home"
    ) || t.contains("arquivo marxista na internet")
}

/// Baixa várias páginas em paralelo e devolve o HTML já parseado.
fn baixar_htmls(urls: &[String], timeout: u64) -> Vec<(String, Option<Html>)> {
    let resultados: Vec<(String, Option<Vec<u8>>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = urls
            .iter()
            .map(|u| {
                scope.spawn(move || match http::get(u, timeout) {
                    Ok(r) if r.status == 200 => (u.clone(), Some(r.bytes.clone())),
                    _ => (u.clone(), None),
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or((String::new(), None)))
            .collect()
    });
    resultados
        .into_iter()
        .map(|(u, b)| (u, b.map(|b| http::html_da_resposta(&b))))
        .collect()
}

/// Índice rápido de um autor: varre poucas páginas do índice e grava os
/// títulos encontrados. Não marca o autor como sincronizado, então a
/// sincronização completa continua podendo complementar os dados.
fn indexar_autor_rapido(autor: &str, url_autor: &str, parar: &AtomicBool) -> Result<usize, SyncErro> {
    let (candidatos, _paginas_ok, falhas_temp) =
        varrer_autor(autor, url_autor, parar, &|_| {}, MAX_PAGINAS_RAPIDO)?;
    if parar.load(Ordering::Relaxed) {
        return Err(SyncErro { interrompido: true, mensagem: "Interrompido".into() });
    }
    let urls_iniciais = crate::db::urls_iniciais();
    let mut linhas: Vec<(String, String, String, String)> = Vec::new();
    for grupo in candidatos.values() {
        for c in grupo.values() {
            if c.titulo.is_empty() || c.titulo.chars().count() < 2 || urls_iniciais.contains(&c.url) {
                continue;
            }
            linhas.push((autor.to_string(), c.titulo.clone(), c.ano.clone(), c.url.clone()));
        }
    }
    let inseridas = crate::db::inserir_obras(&linhas);
    if falhas_temp > 0 && inseridas == 0 {
        return Err(SyncErro {
            interrompido: false,
            mensagem: format!("{falhas_temp} página(s) do autor não carregaram."),
        });
    }
    Ok(inseridas)
}

/// eBooks (EPUB) — cada <article> tem título e autor em <p>.
fn indexar_ebooks(parar: &AtomicBool) -> Result<usize, SyncErro> {
    let (_status, soup) = http::get_html(http::EBOOKS_URL, 30)
        .map_err(|e| SyncErro { interrompido: false, mensagem: e })?;
    let Some(soup) = soup else {
        return Err(SyncErro { interrompido: false, mensagem: "Página de eBooks indisponível.".into() });
    };
    let sel_article = Selector::parse("article").unwrap();
    let sel_a = Selector::parse("a[href]").unwrap();
    let sel_p = Selector::parse("p").unwrap();
    let mut linhas: Vec<(String, String, String, String)> = Vec::new();
    for art in soup.select(&sel_article) {
        if parar.load(Ordering::Relaxed) {
            return Err(SyncErro { interrompido: true, mensagem: "Interrompido".into() });
        }
        let Some(a) = art.select(&sel_a).next() else { continue };
        let Some(href) = a.value().attr("href") else { continue };
        let url = join_url(http::EBOOKS_URL, href);
        if !(eh_epub_url(&url) || eh_pdf_url(&url) || url.to_lowercase().ends_with(".htm") || url.to_lowercase().ends_with(".html")) {
            continue;
        }
        let mut titulo = String::new();
        let mut autor = String::new();
        for p in art.select(&sel_p) {
            let txt = limpar_titulo(&texto_el(p));
            if txt.is_empty() {
                continue;
            }
            if p.value().classes().any(|c| c.eq_ignore_ascii_case("autor")) {
                autor = txt;
            } else if titulo.is_empty() {
                titulo = txt;
            }
        }
        if titulo.is_empty() {
            titulo = titulo_de_slug(&url);
        }
        if titulo.is_empty() || !eh_titulo_valido(&titulo) {
            continue;
        }
        if autor.is_empty() {
            autor = "Coleção de eBooks".into();
        }
        linhas.push((autor, titulo, ano_da_url(&url), url));
    }
    Ok(crate::db::inserir_obras(&linhas))
}

/// Dicionário político: index.htm -> verbetes/<letra>/index.htm -> verbetes.
fn indexar_dicionario(parar: &AtomicBool) -> Result<usize, SyncErro> {
    let (_status, soup) = http::get_html(http::DICIONARIO_URL, 30)
        .map_err(|e| SyncErro { interrompido: false, mensagem: e })?;
    let Some(soup) = soup else {
        return Err(SyncErro { interrompido: false, mensagem: "Índice do dicionário indisponível.".into() });
    };
    let sel_a = Selector::parse("a[href]").unwrap();
    let ja = crate::db::indices_rapidos();
    let mut letras: Vec<String> = Vec::new();
    for a in soup.select(&sel_a) {
        let Some(href) = a.value().attr("href") else { continue };
        let url = join_url(http::DICIONARIO_URL, href);
        let path = url_parts(&url).1;
        if !path.contains("/dicionario/verbetes/") || !path.ends_with("/index.htm") {
            continue;
        }
        if ja.contains(&url) || letras.contains(&url) {
            continue;
        }
        letras.push(url);
    }
    let mut inseridas = 0usize;
    for (url, html) in baixar_htmls(&letras, 30) {
        if parar.load(Ordering::Relaxed) {
            return Err(SyncErro { interrompido: true, mensagem: "Interrompido".into() });
        }
        let Some(soup) = html else { continue };
        let mut linhas: Vec<(String, String, String, String)> = Vec::new();
        for a in soup.select(&sel_a) {
            let Some(href) = a.value().attr("href") else { continue };
            let alvo = join_url(&url, href);
            let path = url_parts(&alvo).1;
            if !path.contains("/dicionario/verbetes/")
                || path.ends_with("/index.htm")
                || path.ends_with("/index.html")
                || !(path.ends_with(".htm") || path.ends_with(".html"))
            {
                continue;
            }
            let titulo = limpar_titulo(&texto_el(a));
            if titulo.chars().count() < 2 || !eh_titulo_valido(&titulo) || url_eh_navegacao(&titulo) {
                continue;
            }
            linhas.push(("Dicionário político".into(), titulo, String::new(), alvo));
        }
        inseridas += crate::db::inserir_obras(&linhas);
        crate::db::marcar_indice_rapido(&url);
    }
    Ok(inseridas)
}

/// Seções temáticas: index.htm -> seções -> documentos linkados.
fn indexar_tematica(parar: &AtomicBool) -> Result<usize, SyncErro> {
    let (_status, soup) = http::get_html(http::TEMATICA_URL, 30)
        .map_err(|e| SyncErro { interrompido: false, mensagem: e })?;
    let Some(soup) = soup else {
        return Err(SyncErro { interrompido: false, mensagem: "Índice temático indisponível.".into() });
    };
    let sel_a = Selector::parse("a[href]").unwrap();
    // páginas de seção (documentos.htm, fascismo.htm, ...)
    let mut secoes: Vec<(String, String)> = Vec::new();
    for a in soup.select(&sel_a) {
        let Some(href) = a.value().attr("href") else { continue };
        let url = join_url(http::TEMATICA_URL, href);
        let (host, path) = url_parts(&url);
        if !host.contains("marxists.org") || !path.contains("/portugues/") {
            continue;
        }
        if !(path.ends_with(".htm") || path.ends_with(".html")) || path.ends_with("/index.htm") {
            continue;
        }
        let nome = limpar_titulo(&texto_el(a));
        if nome.is_empty() || url_eh_navegacao(&nome) || secoes.iter().any(|s| s.1 == url) {
            continue;
        }
        secoes.push((nome, url));
    }
    if secoes.is_empty() {
        return Err(SyncErro { interrompido: false, mensagem: "Nenhuma seção temática encontrada.".into() });
    }

    let urls: Vec<String> = secoes.iter().map(|s| s.1.clone()).collect();
    let paginas = baixar_htmls(&urls, 30);
    let mut inseridas = 0usize;
    for ((nome, url_secao), (_url, html)) in secoes.iter().zip(paginas) {
        if parar.load(Ordering::Relaxed) {
            return Err(SyncErro { interrompido: true, mensagem: "Interrompido".into() });
        }
        let Some(soup) = html else { continue };
        let mut linhas: Vec<(String, String, String, String)> = Vec::new();
        let mut vistos: HashSet<String> = HashSet::new();
        for a in soup.select(&sel_a) {
            let Some(href) = a.value().attr("href") else { continue };
            let alvo = join_url(url_secao, href);
            let (host, path) = url_parts(&alvo);
            if !host.contains("marxists.org") || !path.contains("/portugues/") {
                continue;
            }
            if !(path.ends_with(".htm") || path.ends_with(".html") || path.ends_with(".pdf")) {
                continue;
            }
            if path.ends_with("/index.htm") || path.ends_with("/index.html") {
                continue;
            }
            let titulo = limpar_titulo(&texto_el(a));
            if titulo.chars().count() < 3
                || !eh_titulo_valido(&titulo)
                || url_eh_navegacao(&titulo)
                || norm(&titulo) == norm(nome)
                || !vistos.insert(alvo.clone())
            {
                continue;
            }
            let autor = format!("Temática: {nome}");
            linhas.push((autor, titulo, ano_da_url(&alvo), alvo));
        }
        inseridas += crate::db::inserir_obras(&linhas);
        crate::db::marcar_indice_rapido(&url_secao);
    }
    Ok(inseridas)
}

/// Índice rápido de todo o acervo (títulos dos autores + eBooks + dicionário
/// + seções temáticas). Retomável: o que já foi visitado fica em
/// `indices_rapidos`. Devolve (obras novas, unidades feitas, total, falhas).
pub fn indexar_acervo(
    autores: &HashMap<String, String>,
    parar: &AtomicBool,
    progresso: &(dyn Fn(usize, usize, &str) + Send + Sync),
) -> (usize, usize, usize, Vec<String>) {
    let ja_indices = crate::db::indices_rapidos();
    let ja_sync = crate::db::autores_sincronizados();

    let mut por_url: HashMap<String, Vec<String>> = HashMap::new();
    for (nome, url) in autores {
        por_url.entry(url.clone()).or_default().push(nome.clone());
    }
    let mut jobs: Vec<(String, String)> = por_url
        .into_iter()
        .filter(|(url, nomes)| {
            !ja_indices.contains(url)
                && !nomes.iter().any(|n| ja_sync.contains(n))
        })
        .map(|(url, nomes)| (nome_canonico(&nomes, &url), url))
        .collect();
    jobs.sort_by(|a, b| a.1.cmp(&b.1));

    let mut especiais: Vec<&str> = Vec::new();
    for chave in [CHAVE_EBOOKS, CHAVE_DICIONARIO, CHAVE_TEMATICA] {
        if !ja_indices.contains(chave) {
            especiais.push(chave);
        }
    }

    let total = jobs.len() + especiais.len();
    let feitos = std::sync::atomic::AtomicUsize::new(0);
    let obras = std::sync::atomic::AtomicUsize::new(0);
    let falhas: Mutex<Vec<String>> = Mutex::new(Vec::new());
    let pend = Mutex::new(jobs.into_iter());

    http::set_atraso(0.15);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                if parar.load(Ordering::Relaxed) {
                    break;
                }
                let proximo = pend.lock().unwrap().next();
                let Some((autor, url)) = proximo else { break };
                match indexar_autor_rapido(&autor, &url, parar) {
                    Ok(n) => {
                        crate::db::marcar_indice_rapido(&url);
                        obras.fetch_add(n, Ordering::Relaxed);
                    }
                    Err(e) if e.interrompido => break,
                    Err(e) => falhas.lock().unwrap().push(format!("{autor}: {}", e.mensagem)),
                }
                let f = feitos.fetch_add(1, Ordering::Relaxed) + 1;
                progresso(f, total, &autor);
            });
        }
    });

    for chave in especiais {
        if parar.load(Ordering::Relaxed) {
            break;
        }
        let resultado = match chave {
            CHAVE_EBOOKS => indexar_ebooks(parar),
            CHAVE_DICIONARIO => indexar_dicionario(parar),
            _ => indexar_tematica(parar),
        };
        match resultado {
            Ok(n) => {
                crate::db::marcar_indice_rapido(chave);
                obras.fetch_add(n, Ordering::Relaxed);
            }
            Err(e) if e.interrompido => break,
            Err(e) => falhas.lock().unwrap().push(format!("{chave}: {}", e.mensagem)),
        }
        let f = feitos.fetch_add(1, Ordering::Relaxed) + 1;
        progresso(f, total, chave);
    }
    http::set_atraso(0.0);

    let obras = obras.into_inner();
    let feitos = feitos.into_inner().min(total);
    (obras, feitos, total, falhas.into_inner().unwrap_or_default())
}

