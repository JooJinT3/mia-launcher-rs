//! Download e conversão de obras — port da seção "DOWNLOAD E CONVERSÃO" do MIA_Launcher.py.
use crate::converter::{self, Capitulo};
use crate::http;
use crate::paths;
use crate::text::*;
use crate::site::MAX_CAPITULOS;
use scraper::{Html, Selector};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

#[derive(Debug)]
pub enum ErroObra {
    LinkQuebrado(String),
    Outro(String),
}

impl std::fmt::Display for ErroObra {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErroObra::LinkQuebrado(m) | ErroObra::Outro(m) => write!(f, "{}", m),
        }
    }
}

pub enum ConteudoObra {
    Pdf(Vec<u8>),
    Epub(Vec<u8>),
    Html(Vec<Capitulo>),
}

fn texto_do_soup(soup: &Html) -> String {
    // texto de todos os nós, menos script/style (equivalente a get_text para a checagem de 'object not found')
    fn rec(no: &ego_tree::NodeRef<'_, scraper::node::Node>, out: &mut String, pular: &mut bool) {
        if let Some(el) = no.value().as_element() {
            let nome = el.name().to_string().to_lowercase();
            if matches!(nome.as_str(), "script" | "style") {
                *pular = true;
                return;
            }
        }
        if let Some(t) = no.value().as_text() {
            if !*pular {
                out.push_str(t);
                out.push(' ');
            }
            return;
        }
        for f in no.children() {
            rec(&f, out, pular);
        }
    }
    let mut s = String::new();
    let mut pular = false;
    rec(&*soup.root_element(), &mut s, &mut pular);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Título do capítulo: <h1>, <h2> ou <title> (ignora o título genérico do site).
pub fn titulo_secao(soup: &Html, padrao: &str) -> String {
    for sel_nome in ["h1", "h2", "title"] {
        let sel = Selector::parse(sel_nome).unwrap();
        if let Some(tag) = soup.select(&sel).next() {
            let t = tag.text().collect::<Vec<_>>().join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
            if !t.is_empty() && t.chars().count() < 120 && !t.to_lowercase().contains("marxists") {
                return t;
            }
        }
    }
    padrao.to_string()
}

/// Fragmento XHTML limpo do <body> de uma página (remove lixo de navegação).
pub fn fragmento_limpo(soup: &Html) -> String {
    let sel_body = Selector::parse("body").unwrap();
    let alvo = soup.select(&sel_body).next();
    let no = match alvo {
        Some(el) => *el,
        None => *soup.root_element(),
    };
    let mut saida = String::new();
    serializar_filhos(&no, &mut saida);
    saida.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

fn serializar_no(no: &ego_tree::NodeRef<'_, scraper::node::Node>, saida: &mut String) {
    match no.value() {
        scraper::node::Node::Text(t) => saida.push_str(&escape_xml(t.text.trim())),
        scraper::node::Node::Element(el) => {
            let nome = el.name().to_string().to_lowercase();
            if matches!(
                nome.as_str(),
                "script" | "style" | "nav" | "header" | "footer" | "img" | "iframe" | "form"
                    | "noscript" | "link" | "meta"
            ) {
                return;
            }
            if nome.contains(':') || matches!(nome.as_str(), "font" | "center" | "tt" | "big" | "nobr" | "blink" | "o:p") {
                for f in no.children() {
                    serializar_no(&f, saida);
                }
                return;
            }
            let mut attrs = String::new();
            if let Some(id) = el.attr("id") {
                if !id.is_empty() {
                    attrs.push_str(&format!(" id=\"{}\"", escape_xml(id)));
                }
            }
            if nome == "a" {
                if let Some(href) = el.attr("href") {
                    if href.starts_with('#') {
                        attrs.push_str(&format!(" href=\"{}\"", escape_xml(href)));
                    }
                }
            }
            if matches!(nome.as_str(), "br" | "hr") {
                saida.push_str(&format!("<{}{} />", nome, attrs));
                return;
            }
            saida.push_str(&format!("<{}{}>", nome, attrs));
            for f in no.children() {
                serializar_no(&f, saida);
            }
            saida.push_str(&format!("</{}>", nome));
        }
        _ => {
            for f in no.children() {
                serializar_no(&f, saida);
            }
        }
    }
}

fn serializar_filhos(no: &ego_tree::NodeRef<'_, scraper::node::Node>, saida: &mut String) {
    for f in no.children() {
        serializar_no(&f, saida);
    }
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn coletar_capitulos(soup: &Html, url: &str) -> Vec<String> {
    let base = match url.rfind('/') {
        Some(i) => format!("{}/", &url[..=i]),
        None => url.to_string(),
    };
    let sel = Selector::parse("a[href]").unwrap();
    let mut links: Vec<String> = Vec::new();
    for a in soup.select(&sel) {
        let Some(h) = a.value().attr("href") else { continue };
        let h = h.trim();
        if h.is_empty() || h.starts_with('#') || h.starts_with("mailto") || h.starts_with("javascript") || h.contains('#') {
            continue;
        }
        let u = join_url_pub(url, h).to_lowercase();
        if u.starts_with(&base.to_lowercase())
            && (u.ends_with(".htm") || u.ends_with(".html"))
            && !u.ends_with("/index.htm")
            && !u.ends_with("/index.html")
            && !links.contains(&u)
        {
            links.push(u);
        }
    }
    links.truncate(MAX_CAPITULOS);
    links
}

fn join_url_pub(base: &str, href: &str) -> String {
    if let Ok(b) = reqwest::Url::parse(base) {
        if let Ok(u) = b.join(href) {
            return u.to_string();
        }
    }
    href.to_string()
}

/// Baixa a obra do site. Retorna Pdf(bytes), Epub(bytes) ou Html(capítulos).
/// `prog` recebe fração 0.0–1.0 da atividade toda (página + capítulos + conversão).
pub fn obter_conteudo_obra(
    url: &str,
    titulo_padrao: &str,
    prog: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) -> Result<ConteudoObra, ErroObra> {
    // a página principal pode ser o PDF/ePub inteiro ou uma página HTML com capítulos
    let escala_principal = if eh_pdf_url(url) || eh_epub_url(url) { 0.9 } else { 0.15 };
    let resp = {
        let p = prog.clone();
        let cb = move |lido: u64, total: u64| {
            if let Some(p) = &p {
                let f = if total > 0 { lido as f64 / total as f64 } else { 0.5 };
                p((f * escala_principal as f64) as f32);
            }
        };
        if prog.is_some() {
            http::get_prog(url, 40, &cb)
        } else {
            http::get(url, 40)
        }
    }
    .map_err(|e| {
        if e == "Interrompido" {
            ErroObra::Outro("Interrompido".into())
        } else {
            ErroObra::Outro(format!("Sem conexão ou servidor indisponível ({e})."))
        }
    })?;
    if resp.status == 404 || resp.status == 410 {
        return Err(ErroObra::LinkQuebrado(
            "Este link não existe mais no site (erro 404 / 'Object not found').".into(),
        ));
    }
    if resp.status != 200 {
        return Err(ErroObra::Outro(format!("O servidor respondeu com erro {}.", resp.status)));
    }
    if resp.bytes.starts_with(b"%PDF-") {
        return Ok(ConteudoObra::Pdf(resp.bytes));
    }
    if eh_pdf_url(url) {
        return Err(ErroObra::LinkQuebrado("O link .pdf não devolveu um PDF válido.".into()));
    }
    if eh_epub_url(url) {
        if resp.bytes.starts_with(b"PK") {
            return Ok(ConteudoObra::Epub(resp.bytes));
        }
        return Err(ErroObra::LinkQuebrado("O link .epub não devolveu um ePub válido.".into()));
    }

    let soup = http::html_da_resposta(&resp.bytes);
    let texto_ini: String = texto_do_soup(&soup).chars().take(400).collect::<String>().to_lowercase();
    if texto_ini.contains("object not found") {
        return Err(ErroObra::LinkQuebrado("O site devolveu a página 'Object not found'.".into()));
    }

    let ul = url.to_lowercase();
    let eh_indice = ul.ends_with("/index.htm") || ul.ends_with("/index.html") || ul.ends_with('/');
    let caps_urls = if eh_indice { coletar_capitulos(&soup, url) } else { Vec::new() };

    let mut capitulos: Vec<Capitulo> = Vec::new();
    let tit = titulo_secao(&soup, if !caps_urls.is_empty() { "Apresentação" } else { titulo_padrao });
    let corpo0 = fragmento_limpo(&soup);
    capitulos.push((tit, corpo0));

    if !caps_urls.is_empty() {
        // baixa os capítulos em paralelo (8 threads); Html não é Send,
        // então as threads devolvem os bytes e o parse acontece aqui
        let feitas = AtomicUsize::new(0);
        let total_caps = caps_urls.len().max(1);
        let paginas_bytes: Vec<(usize, Option<Vec<u8>>)> = std::thread::scope(|scope| {
            let handles: Vec<_> = caps_urls
                .iter()
                .enumerate()
                .map(|(n, u)| {
                    let feitas = &feitas;
                    let prog = prog.clone();
                    scope.spawn(move || {
                        let r = http::get(u, 40).ok().filter(|r| r.status == 200);
                        let done = feitas.fetch_add(1, Ordering::Relaxed) + 1;
                        if let Some(p) = &prog {
                            p(0.15 + 0.75 * (done as f32 / total_caps as f32));
                        }
                        (n, r.map(|r| r.bytes.clone()))
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap_or((usize::MAX, None))).collect()
        });
        let paginas: Vec<(usize, Option<Html>)> = paginas_bytes
            .into_iter()
            .map(|(n, b)| (n, b.map(|b| http::html_da_resposta(&b))))
            .collect();
        let mut com_texto: Vec<(usize, Capitulo)> = Vec::new();
        for (n, s) in paginas {
            if let Some(s) = s {
                let titulo = titulo_secao(&s, &format!("Capítulo {}", n + 1));
                com_texto.push((n, (titulo, fragmento_limpo(&s))));
            }
        }
        com_texto.sort_by_key(|(n, _)| *n);
        capitulos.extend(com_texto.into_iter().map(|(_, c)| c));
    }

    // remove capítulos sem texto
    capitulos.retain(|(_, corpo)| {
        let doc = Html::parse_fragment(corpo);
        doc.root_element().text().collect::<String>().trim().chars().count() > 0
    });
    if capitulos.is_empty() {
        return Err(ErroObra::Outro("A página não tem texto para converter.".into()));
    }
    Ok(ConteudoObra::Html(capitulos))
}

fn gerar_formato(autor: &str, titulo: &str, ano: &str, fmt: &str, capitulos: &[Capitulo]) -> Result<PathBuf, ErroObra> {
    let destino = paths::caminho_obra(autor, ano, titulo, fmt);
    if let Some(pai) = destino.parent() {
        let _ = std::fs::create_dir_all(pai);
    }
    let capa = paths::caminho_capa_obra(autor, ano, titulo);
    let capa_opt = if capa.exists() { Some(capa.as_path()) } else { None };
    let base = crate::paths::nome_base(autor, ano, titulo);
    converter::gravar_formato(&destino, fmt, &base, autor, titulo, ano, capitulos, capa_opt)
        .map_err(ErroObra::Outro)
}

/// Baixa a obra e já entrega no formato escolhido.
/// `prog` recebe fração 0.0–1.0 (download → conversão).
pub fn baixar_obra(
    autor: &str,
    titulo: &str,
    ano: &str,
    url: &str,
    fmt: &str,
    prog: Option<Arc<dyn Fn(f32) + Send + Sync>>,
) -> Result<PathBuf, ErroObra> {
    let fmt = fmt.to_uppercase();
    let _ = std::fs::create_dir_all(paths::pasta_formato(&fmt));
    let destino = paths::caminho_obra(autor, ano, titulo, &fmt);
    if converter::arquivo_valido(&destino) {
        return Ok(destino);
    }
    let _ = std::fs::remove_file(&destino); // arquivo corrompido de tentativa anterior

    match obter_conteudo_obra(url, titulo, prog.clone())? {
        ConteudoObra::Pdf(dados) => {
            if fmt == "PDF" {
                let tmp = PathBuf::from(format!("{}.tmp", destino.to_string_lossy()));
                std::fs::write(&tmp, &dados).map_err(|e| ErroObra::Outro(e.to_string()))?;
                std::fs::rename(&tmp, &destino).map_err(|e| ErroObra::Outro(e.to_string()))?;
                if let Some(p) = &prog {
                    p(0.98);
                }
                return Ok(destino);
            }
            let capitulos = converter::capitulos_de_pdf_bytes(&dados).map_err(ErroObra::Outro)?;
            if let Some(p) = &prog {
                p(0.95);
            }
            gerar_formato(autor, titulo, ano, &fmt, &capitulos)
        }
        ConteudoObra::Html(capitulos) => {
            if let Some(p) = &prog {
                p(0.95);
            }
            gerar_formato(autor, titulo, ano, &fmt, &capitulos)
        }
        ConteudoObra::Epub(dados) => {
            if fmt != "EPUB" {
                return Err(ErroObra::Outro(
                    "Este título está disponível apenas em EPUB. Escolha EPUB no seletor de formato e baixe novamente.".into(),
                ));
            }
            let tmp = PathBuf::from(format!("{}.tmp", destino.to_string_lossy()));
            std::fs::write(&tmp, &dados).map_err(|e| ErroObra::Outro(e.to_string()))?;
            std::fs::rename(&tmp, &destino).map_err(|e| ErroObra::Outro(e.to_string()))?;
            if let Some(p) = &prog {
                p(0.98);
            }
            Ok(destino)
        }
    }
}

/// Converte uma obra já baixada para outro formato.
pub struct ObraLocal {
    pub autor: String,
    pub titulo: String,
    pub ano: String,
    pub url: String,
    pub arquivo: Option<PathBuf>,
}

pub fn converter_obra_local(obra: &ObraLocal, fmt: &str) -> Result<PathBuf, ErroObra> {
    let destino = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, fmt);
    if converter::arquivo_valido(&destino) {
        return Ok(destino);
    }
    if !obra.url.is_empty() && obra.url.to_lowercase().starts_with("http") {
        return baixar_obra(&obra.autor, &obra.titulo, &obra.ano, &obra.url, fmt, None); // melhor fidelidade
    }
    if let Some(origem) = &obra.arquivo {
        if origem.to_string_lossy().to_lowercase().ends_with(".pdf") && origem.exists() {
            let dados = std::fs::read(origem).map_err(|e| ErroObra::Outro(e.to_string()))?;
            let capitulos = converter::capitulos_de_pdf_bytes(&dados).map_err(ErroObra::Outro)?;
            return gerar_formato(&obra.autor, &obra.titulo, &obra.ano, fmt, &capitulos);
        }
    }
    Err(ErroObra::Outro(
        "Não há fonte para converter: só funciona com PDFs locais ou obras do catálogo.".into(),
    ))
}

/// Segundo plano: apaga PDFs corrompidos ou que são só a página 'Object not found'.
pub fn limpar_pdfs_invalidos() {
    let marcador = paths::pdfs_verificados_path();
    let verificados: std::collections::HashSet<String> = std::fs::read_to_string(&marcador)
        .map(|s| s.lines().map(|l| l.to_string()).collect())
        .unwrap_or_default();
    let pasta = paths::pasta_formato("PDF");
    let Ok(entradas) = std::fs::read_dir(&pasta) else { return };
    let mut novos = Vec::new();
    for e in entradas.flatten() {
        let nome = e.file_name().to_string_lossy().to_string();
        if !nome.to_lowercase().ends_with(".pdf") || verificados.contains(&nome) {
            continue;
        }
        let caminho = e.path();
        let mut invalido = !converter::pdf_valido(&caminho);
        if !invalido {
            // checa se a 1ª página é a página 'Object not found' do servidor
            if let Ok(dados) = std::fs::read(&caminho) {
                if let Ok(texto) = converter::extrair_texto_pdf(&dados) {
                    let ini: String = texto.chars().take(600).collect::<String>().to_lowercase();
                    invalido = ini.contains("object not found") || ini.contains("requested url was not found");
                } else {
                    invalido = true;
                }
            }
        }
        if invalido {
            let _ = std::fs::remove_file(&caminho);
            // remove a capa correspondente (nome: autor_ano_titulo.png a partir de "autor - ano - titulo.pdf")
            if let Some(base) = nome.strip_suffix(".pdf") {
                let partes: Vec<&str> = base.splitn(3, " - ").collect();
                if partes.len() == 3 {
                    let capa = paths::caminho_capa_obra(partes[0], partes[1], partes[2]);
                    let _ = std::fs::remove_file(capa);
                }
            }
        } else {
            novos.push(nome);
        }
    }
    if !novos.is_empty() {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&marcador) {
            let _ = writeln!(f, "{}", novos.join("\n"));
        }
    }
}
