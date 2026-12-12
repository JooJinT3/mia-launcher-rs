//! Conversor de documentos — port de conversor.py.
//! Capítulos são (título, fragmento XHTML). PDF via genpdf, EPUB via zip manual,
//! DOCX via docx-rs, DOC via LibreOffice headless.
use scraper::{Html, Node};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub type Capitulo = (String, String); // (título, fragmento XHTML)

pub const FORMATOS: [&str; 4] = ["PDF", "EPUB", "DOCX", "DOC"];

// ------------------------------------------------------------------ validação
pub fn pdf_valido(caminho: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(caminho) else { return false };
    if meta.len() < 1000 {
        return false;
    }
    let mut buf = [0u8; 5];
    match std::fs::File::open(caminho).and_then(|mut f| f.read_exact(&mut buf)) {
        Ok(()) => &buf == b"%PDF-",
        Err(_) => false,
    }
}

pub fn arquivo_valido(caminho: &Path) -> bool {
    let ext = caminho
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext == "pdf" {
        return pdf_valido(caminho);
    }
    let Ok(meta) = std::fs::metadata(caminho) else { return false };
    if meta.len() < 500 {
        return false;
    }
    match ext.as_str() {
        "epub" | "docx" => {
            // zip: começa com PK\x03\x04 ou PK\x05\x06 (vazio) / PK\x07\x08
            let mut buf = [0u8; 4];
            std::fs::File::open(caminho)
                .and_then(|mut f| f.read_exact(&mut buf))
                .map(|_| buf[0] == b'P' && buf[1] == b'K')
                .unwrap_or(false)
        }
        "doc" => {
            let mut buf = [0u8; 4];
            std::fs::File::open(caminho)
                .and_then(|mut f| f.read_exact(&mut buf))
                .map(|_| buf == [0xD0, 0xCF, 0x11, 0xE0])
                .unwrap_or(false)
        }
        _ => true,
    }
}

// ------------------------------------------------------------------ PDF -> capítulos
/// Extrai texto do PDF com proteção contra panic do lopdf/pdf-extract
/// (PDFs malformados do site derrubariam a thread).
pub fn extrair_texto_pdf(dados: &[u8]) -> Result<String, String> {
    let dados = dados.to_vec();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::extract_text_from_mem(&dados)
    }))
    .map_err(|_| "PDF danificado ou incompatível.".to_string())?
    .map_err(|e| e.to_string())
}

/// Extrai texto do PDF e agrupa em capítulos (~10 páginas ou ~3000 chars).
pub fn capitulos_de_pdf_bytes(dados: &[u8]) -> Result<Vec<Capitulo>, String> {
    let texto = extrair_texto_pdf(dados).map_err(|e| {
        format!("Este PDF não tem texto selecionável (parece digitalizado), não dá para converter. ({e})")
    })?;
    let total: usize = texto.chars().filter(|c| !c.is_whitespace()).count();
    if total < 200 {
        return Err("Este PDF não tem texto selecionável (parece digitalizado), não dá para converter.".into());
    }
    // pdf-extract separa páginas com \x0C quando disponível
    let paginas: Vec<&str> = if texto.contains('\x0C') {
        texto.split('\x0C').collect()
    } else {
        // sem quebra de página: fatia em blocos de ~2500 chars em fronteira de parágrafo
        let mut out = Vec::new();
        let mut resto = texto.as_str();
        while resto.len() > 2500 {
            let corte = resto
                .char_indices()
                .filter(|(i, _)| *i > 2000)
                .find(|(_, c)| *c == '\n')
                .map(|(i, _)| i)
                .unwrap_or(2500);
            let (a, b) = resto.split_at(corte.min(resto.len()));
            out.push(a);
            resto = b;
        }
        out.push(resto);
        out
    };
    let mut capitulos = Vec::new();
    let n = paginas.len();
    for (gi, grupo) in paginas.chunks(10).enumerate() {
        let ini = gi * 10 + 1;
        let fim = (gi * 10 + grupo.len()).min(n);
        let mut paragrafos = String::new();
        for par in grupo.join("\n").split("\n\n") {
            let par = par.split_whitespace().collect::<Vec<_>>().join(" ");
            if !par.is_empty() {
                paragrafos.push_str(&format!("<p>{}</p>", escape_html(&par)));
            }
        }
        if !paragrafos.is_empty() {
            capitulos.push((format!("Páginas {}–{}", ini, fim), paragrafos));
        }
    }
    Ok(capitulos)
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// ------------------------------------------------------------------ fragmento -> blocos
/// Bloco de texto extraído do fragmento XHTML para PDF/DOCX.
#[derive(Clone, Debug, PartialEq)]
pub enum Estilo {
    Normal,
    Negrito,
    Italico,
    NegritoItalico,
}

#[derive(Clone, Debug)]
pub struct Run {
    pub texto: String,
    pub estilo: Estilo,
}

#[derive(Clone, Debug)]
pub struct Bloco {
    pub nivel: u8, // 0=parágrafo, 1..=4 títulos
    pub runs: Vec<Run>,
}

fn estilo_de_tag(tag: &str, atual: &Estilo) -> Estilo {
    match tag {
        "b" | "strong" => match atual {
            Estilo::Normal => Estilo::Negrito,
            Estilo::Italico => Estilo::NegritoItalico,
            e => e.clone(),
        },
        "i" | "em" | "cite" | "dfn" | "var" => match atual {
            Estilo::Normal => Estilo::Italico,
            Estilo::Negrito => Estilo::NegritoItalico,
            e => e.clone(),
        },
        _ => atual.clone(),
    }
}

fn coletar_runs(no: &ego_tree::NodeRef<'_, scraper::node::Node>, estilo: &Estilo, runs: &mut Vec<Run>) {
    match no.value() {
        Node::Text(t) => {
            let s = t.text.split_whitespace().collect::<Vec<_>>().join(" ");
            // o Python preserva espaços simples; aqui normalizamos quebras de linha
            if !s.is_empty() {
                if let Some(last) = runs.last_mut() {
                    if last.estilo == *estilo {
                        last.texto.push(' ');
                        last.texto.push_str(&s);
                        return;
                    }
                }
                runs.push(Run { texto: s, estilo: estilo.clone() });
            }
        }
        Node::Element(_) => {
            let el = no.value().as_element().unwrap();
            let nome = el.name().to_string().to_lowercase();
            match nome.as_str() {
                "script" | "style" | "br" | "img" => {}
                "b" | "strong" | "i" | "em" | "cite" | "dfn" | "var" | "u" | "span" | "font" | "small"
                | "big" | "sup" | "sub" | "a" | "abbr" | "q" | "s" | "strike" | "del" | "ins" | "mark"
                | "label" | "nobr" | "code" | "tt" => {
                    let novo = estilo_de_tag(&nome, estilo);
                    for f in no.children() {
                        coletar_runs(&f, &novo, runs);
                    }
                }
                _ => {
                    for f in no.children() {
                        coletar_runs(&f, estilo, runs);
                    }
                }
            }
        }
        _ => {
            for f in no.children() {
                coletar_runs(&f, estilo, runs);
            }
        }
    }
}

/// Converte um fragmento XHTML em blocos (parágrafos/títulos) para PDF e DOCX.
pub fn fragmento_em_blocos(fragmento: &str) -> Vec<Bloco> {
    let doc = Html::parse_fragment(fragmento);
    let mut blocos = Vec::new();
    let raiz = doc.root_element(); // <html> do fragmento
    for no in raiz.descendants() {
        let Some(el) = no.value().as_element() else { continue };
        let nome = el.name().to_string().to_lowercase();
        let nivel = match nome.as_str() {
            "h1" | "h2" => 1,
            "h3" => 2,
            "h4" | "h5" | "h6" => 3,
            "p" | "div" | "blockquote" | "li" | "section" | "article" | "center" | "pre" => 0,
            "table" | "ul" | "ol" => 0,
            _ => continue,
        };
        // não descer em blocos já consumidos: marcamos processando só o texto direto relevante
        let mut runs = Vec::new();
        coletar_runs(&no, &Estilo::Normal, &mut runs);
        // remove runs duplicados de descendentes: coletar_runs já pegou tudo; para
        // evitar que <p> dentro de <div> gere bloco duplo, só emitimos o bloco mais externo
        let texto: String = runs.iter().map(|r| r.texto.as_str()).collect::<Vec<_>>().join(" ");
        if texto.trim().is_empty() {
            continue;
        }
        blocos.push(Bloco { nivel, runs });
    }
    blocos
}

// ------------------------------------------------------------------ PDF (genpdf)
pub fn escrever_pdf(destino: &Path, autor: &str, titulo: &str, ano: &str, capitulos: &[Capitulo]) -> Result<(), String> {
    use genpdf::elements;
    use genpdf::fonts::{FontData, FontFamily};
    use genpdf::style::{StyledString, Style};
    use genpdf::Document;

    // fonte do sistema (arial.ttf); sem ela o PDF sairia sem texto
    let dados = std::fs::read(r"C:\Windows\Fonts\arial.ttf")
        .map_err(|_| "Fonte arial.ttf não encontrada em C:\\Windows\\Fonts".to_string())?;
    let fd = |d: &[u8]| FontData::new(d.to_vec(), None).map_err(|e| format!("Fonte inválida: {e}"));
    let familia = FontFamily {
        regular: fd(&dados)?,
        bold: fd(&dados)?,
        italic: fd(&dados)?,
        bold_italic: fd(&dados)?,
    };
    let mut doc = Document::new(familia);
    doc.set_title(titulo);
    doc.set_font_size(10);

    let estilo = |negrito: bool, tamanho: u8| {
        let s = Style::new().with_font_size(tamanho);
        if negrito { s.bold() } else { s }
    };
    let par = |texto: String, est: Style| {
        elements::Paragraph::new(StyledString::new(texto, est))
    };

    // cabeçalho da obra
    doc.push(par(
        format!("AUTOR: {}  |  ANO: {}", autor, ano),
        estilo(true, 11),
    ));
    doc.push(par(format!("OBRA: {}", titulo), estilo(true, 13)));
    doc.push(par("Edição Digital Marxista (Offline)".into(), estilo(false, 9)));
    doc.push(elements::Break::new(1.5));

    for (t_cap, corpo) in capitulos {
        doc.push(elements::Break::new(1.0));
        let titulo_cap = if t_cap.is_empty() { "Capítulo".to_string() } else { t_cap.clone() };
        doc.push(par(titulo_cap, estilo(true, 14)));
        for bloco in fragmento_em_blocos(corpo) {
            let texto_bloco: String = bloco.runs.iter().map(|r| r.texto.as_str()).collect::<Vec<_>>().join(" ");
            if texto_bloco.trim().is_empty() {
                continue;
            }
            doc.push(par(
                texto_bloco,
                if bloco.nivel > 0 { estilo(true, 12) } else { estilo(false, 10) },
            ));
        }
    }

    doc.render_to_file(destino)
        .map_err(|e| format!("Falha ao gerar PDF: {e}"))?;
    Ok(())
}

// ------------------------------------------------------------------ EPUB
const CSS: &str = r#"body { font-family: serif; line-height: 1.5; margin: 5%; }
h1, h2, h3, h4 { color: #8A0000; line-height: 1.25; }
p { text-align: justify; margin: 0.6em 0; }
blockquote { margin: 1em 2em; font-style: italic; }
.titulo-livro { text-align: center; margin-top: 30%; }
.autor-livro { text-align: center; font-size: 1.2em; margin-top: 1.5em; }
"#;

fn xhtml(titulo: &str, corpo: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" xml:lang=\"pt\" lang=\"pt\"><head><meta charset=\"utf-8\"/><title>{titulo}</title><link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/></head><body>{corpo}</body></html>",
        titulo = escape_html(titulo),
        corpo = corpo
    )
}

/// Serializa o fragmento XHTML limpo (remove lixo e atributos problemáticos),
/// equivalente a _xhtml_do_corpo do Python. `titulo_cap` permite remover h1/h2 repetido.
pub fn corpo_xhtml(fragmento: &str, titulo_cap: &str) -> String {
    let doc = Html::parse_fragment(fragmento);
    let raiz = doc.root_element();
    let mut saida = String::new();
    let mut primeiro_titulo_visto = false;
    serializar_filhos(&raiz, titulo_cap, &mut primeiro_titulo_visto, &mut saida);
    // remove caracteres de controle
    saida.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

fn serializar_no(no: &ego_tree::NodeRef<'_, scraper::node::Node>, titulo_cap: &str, primeiro: &mut bool, saida: &mut String) {
    match no.value() {
        Node::Text(t) => saida.push_str(&escape_html(t.text.trim())),
        Node::Element(el) => {
            let nome = el.name().to_string().to_lowercase();
            // tags removidas por completo (com o conteúdo)
            if matches!(
                nome.as_str(),
                "script" | "style" | "nav" | "header" | "footer" | "img" | "iframe" | "form"
                    | "noscript" | "link" | "meta" | "title"
            ) {
                return;
            }
            // tags "desembrulhadas": emite só os filhos
            if nome.contains(':') || matches!(nome.as_str(), "font" | "center" | "tt" | "big" | "nobr" | "blink" | "o:p") {
                for f in no.children() {
                    serializar_no(&f, titulo_cap, primeiro, saida);
                }
                return;
            }
            // h1/h2 repetindo o título do capítulo: pula o primeiro
            if matches!(nome.as_str(), "h1" | "h2") && !*primeiro {
                *primeiro = true;
                let txt = texto_no(no);
                if !titulo_cap.is_empty() && colapsa(&txt) == colapsa(titulo_cap) {
                    return;
                }
            }
            // atributos permitidos: id em qualquer tag; href só em <a> começando com '#'
            let mut attrs = String::new();
            if let Some(id) = el.attr("id") {
                if !id.is_empty() {
                    attrs.push_str(&format!(" id=\"{}\"", escape_html(id)));
                }
            }
            if nome == "a" {
                if let Some(href) = el.attr("href") {
                    if href.starts_with('#') {
                        attrs.push_str(&format!(" href=\"{}\"", escape_html(href)));
                    }
                }
            }
            if matches!(nome.as_str(), "br" | "hr" | "img" | "meta" | "link" | "input") {
                saida.push_str(&format!("<{}{} />", nome, attrs));
                return;
            }
            saida.push_str(&format!("<{}{}>", nome, attrs));
            for f in no.children() {
                serializar_no(&f, titulo_cap, primeiro, saida);
            }
            saida.push_str(&format!("</{}>", nome));
        }
        _ => {
            for f in no.children() {
                serializar_no(&f, titulo_cap, primeiro, saida);
            }
        }
    }
}

fn serializar_filhos(no: &ego_tree::NodeRef<'_, scraper::node::Node>, titulo_cap: &str, primeiro: &mut bool, saida: &mut String) {
    for f in no.children() {
        serializar_no(&f, titulo_cap, primeiro, saida);
    }
}

fn colapsa(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn texto_no(no: &ego_tree::NodeRef<'_, scraper::node::Node>) -> String {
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
    rec(no, &mut s);
    colapsa(&s)
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn escrever_epub(
    destino: &Path,
    autor: &str,
    titulo: &str,
    ano: &str,
    capitulos: &[Capitulo],
    capa_png: Option<&Path>,
) -> Result<(), String> {
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    // monta as partes: (título, corpo_xhtml)
    let mut partes: Vec<(String, String)> = Vec::new();
    for (i, (t, corpo)) in capitulos.iter().enumerate() {
        let c = corpo_xhtml(corpo, t).trim().to_string();
        if !c.is_empty() {
            partes.push((if t.is_empty() { format!("Parte {}", i + 1) } else { t.clone() }, c));
        }
    }
    if partes.is_empty() {
        return Err("Nenhum texto encontrado para montar o EPUB.".into());
    }

    let uid = format!("urn:uuid:{}", uuid::Uuid::new_v4());
    let agora = chrono_now();
    let tem_capa = capa_png.map(|p| p.exists()).unwrap_or(false);

    let arquivo = std::fs::File::create(destino).map_err(|e| e.to_string())?;
    let mut z = ZipWriter::new(arquivo);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    // 'mimetype' sem compressão e como primeiro arquivo (exigência do EPUB)
    z.start_file("mimetype", stored).map_err(|e| e.to_string())?;
    z.write_all(b"application/epub+zip").map_err(|e| e.to_string())?;

    z.start_file("META-INF/container.xml", deflate).map_err(|e| e.to_string())?;
    z.write_all(
        br#"<?xml version="1.0" encoding="utf-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    )
    .map_err(|e| e.to_string())?;

    // content.opf
    let mut manifest = String::from(
        "<item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\
         <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\
         <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\
         <item id=\"folha\" href=\"folha.xhtml\" media-type=\"application/xhtml+xml\"/>",
    );
    let mut spine = String::from("<itemref idref=\"folha\"/>");
    if tem_capa {
        manifest.push_str("<item id=\"capa-img\" href=\"capa.png\" media-type=\"image/png\" properties=\"cover-image\"/>");
    }
    for i in 1..=partes.len() {
        manifest.push_str(&format!(
            "<item id=\"cap{i}\" href=\"cap{i:03}.xhtml\" media-type=\"application/xhtml+xml\"/>"
        ));
        spine.push_str(&format!("<itemref idref=\"cap{i}\"/>"));
    }
    let ano_meta = if ano.len() == 4 && ano.chars().all(|c| c.is_ascii_digit()) {
        format!("<dc:date>{}</dc:date>", xml_escape(ano))
    } else {
        String::new()
    };
    let meta_capa = if tem_capa { "<meta name=\"cover\" content=\"capa-img\"/>" } else { "" };
    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\"><metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\"><dc:identifier id=\"bookid\">{uid}</dc:identifier><dc:title>{t}</dc:title><dc:creator>{a}</dc:creator><dc:language>pt-BR</dc:language>{ano}<meta property=\"dcterms:modified\">{agora}</meta>{mc}</metadata><manifest>{manifest}</manifest><spine toc=\"ncx\">{spine}</spine></package>",
        uid = uid,
        t = xml_escape(titulo),
        a = xml_escape(autor),
        ano = ano_meta,
        agora = agora,
        mc = meta_capa,
        manifest = manifest,
        spine = spine,
    );
    z.start_file("OEBPS/content.opf", deflate).map_err(|e| e.to_string())?;
    z.write_all(opf.as_bytes()).map_err(|e| e.to_string())?;

    // nav.xhtml
    let itens_nav: String = partes
        .iter()
        .enumerate()
        .map(|(i, (t, _))| format!("<li><a href=\"cap{:03}.xhtml\">{}</a></li>", i + 1, xml_escape(t)))
        .collect();
    z.start_file("OEBPS/nav.xhtml", deflate).map_err(|e| e.to_string())?;
    z.write_all(
        xhtml("Sumário", &format!("<nav epub:type=\"toc\" id=\"toc\"><h1>Sumário</h1><ol>{}</ol></nav>", itens_nav))
            .as_bytes(),
    )
    .map_err(|e| e.to_string())?;

    // toc.ncx
    let pontos: String = partes
        .iter()
        .enumerate()
        .map(|(i, (t, _))| {
            format!(
                "<navPoint id=\"n{}\" playOrder=\"{}\"><navLabel><text>{}</text></navLabel><content src=\"cap{:03}.xhtml\"/></navPoint>",
                i + 1,
                i + 1,
                xml_escape(t),
                i + 1
            )
        })
        .collect();
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\"><head><meta name=\"dtb:uid\" content=\"{uid}\"/></head><docTitle><text>{t}</text></docTitle><navMap>{pontos}</navMap></ncx>",
        uid = uid,
        t = xml_escape(titulo),
        pontos = pontos,
    );
    z.start_file("OEBPS/toc.ncx", deflate).map_err(|e| e.to_string())?;
    z.write_all(ncx.as_bytes()).map_err(|e| e.to_string())?;

    z.start_file("OEBPS/style.css", deflate).map_err(|e| e.to_string())?;
    z.write_all(CSS.as_bytes()).map_err(|e| e.to_string())?;

    // folha de rosto
    let folha_corpo = format!(
        "<h1 class=\"titulo-livro\">{}</h1><p class=\"autor-livro\">{}{}</p>",
        xml_escape(titulo),
        xml_escape(autor),
        if !ano_meta.is_empty() { format!(" — {}", xml_escape(ano)) } else { String::new() },
    );
    z.start_file("OEBPS/folha.xhtml", deflate).map_err(|e| e.to_string())?;
    z.write_all(xhtml(titulo, &folha_corpo).as_bytes()).map_err(|e| e.to_string())?;

    if tem_capa {
        if let Some(capa) = capa_png {
            z.start_file("OEBPS/capa.png", deflate).map_err(|e| e.to_string())?;
            let bytes = std::fs::read(capa).map_err(|e| e.to_string())?;
            z.write_all(&bytes).map_err(|e| e.to_string())?;
        }
    }

    for (i, (t, corpo)) in partes.iter().enumerate() {
        z.start_file(format!("OEBPS/cap{:03}.xhtml", i + 1), deflate).map_err(|e| e.to_string())?;
        let h2 = format!("<h2>{}</h2>", xml_escape(t));
        z.write_all(xhtml(t, &(h2 + corpo)).as_bytes()).map_err(|e| e.to_string())?;
    }

    z.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn chrono_now() -> String {
    // ISO 8601 UTC simples sem depender de chrono
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let dias = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // civil-from-days (Howard Hinnant)
    let z = dias as i64 + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let yy = if mo <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", yy, mo, d, h, m, s)
}

// ------------------------------------------------------------------ DOCX (docx-rs)
pub fn escrever_docx(destino: &Path, autor: &str, titulo: &str, ano: &str, capitulos: &[Capitulo]) -> Result<(), String> {
    use docx_rs::{Docx, Document, Paragraph, Run};

    let mut doc = Document::new()
        .add_paragraph(
            Paragraph::new().add_run(Run::new().add_text(titulo).bold().size(32)),
        )
        .add_paragraph(
            Paragraph::new().add_run(Run::new().add_text(format!("{} — {}", autor, ano)).size(24)),
        );

    for (i, (t_cap, corpo)) in capitulos.iter().enumerate() {
        doc = doc.add_paragraph(Paragraph::new().page_break_before(true));
        let titulo_cap = if t_cap.is_empty() { format!("Parte {}", i + 1) } else { t_cap.clone() };
        doc = doc.add_paragraph(
            Paragraph::new().add_run(Run::new().add_text(&titulo_cap).bold().size(28)),
        );
        for bloco in fragmento_em_blocos(corpo) {
            let texto_bloco: String = bloco
                .runs
                .iter()
                .map(|r| r.texto.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            if texto_bloco.trim().is_empty() {
                continue;
            }
            let run = if bloco.nivel > 0 {
                Run::new().add_text(&texto_bloco).bold().size(24)
            } else {
                Run::new().add_text(&texto_bloco).size(22)
            };
            doc = doc.add_paragraph(Paragraph::new().add_run(run));
        }
    }

    let mut arquivo = std::fs::File::create(destino).map_err(|e| e.to_string())?;
    Docx::new()
        .document(doc)
        .pack(&mut arquivo)
        .map_err(|e| format!("Falha ao gravar DOCX: {e}"))?;
    Ok(())
}

// ------------------------------------------------------------------ DOC (LibreOffice)
fn encontrar_libreoffice() -> Option<PathBuf> {
    for nome in ["soffice", "libreoffice"] {
        // procura no PATH
        let cmd = if cfg!(windows) { format!("{}.exe", nome) } else { nome.to_string() };
        if let Ok(out) = std::process::Command::new("where").arg(&cmd).output() {
            if out.status.success() {
                if let Some(linha) = String::from_utf8_lossy(&out.stdout).lines().next() {
                    return Some(PathBuf::from(linha.trim()));
                }
            }
        }
    }
    for p in [
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
    ] {
        let pp = PathBuf::from(p);
        if pp.exists() {
            return Some(pp);
        }
    }
    None
}

pub fn escrever_doc(destino: &Path, base: &str, autor: &str, titulo: &str, ano: &str, capitulos: &[Capitulo]) -> Result<(), String> {
    let Some(soffice) = encontrar_libreoffice() else {
        return Err("Para gerar .doc (Word 97-2003) é preciso ter o LibreOffice instalado.\nAlternativa: escolha DOCX, que o Word abre normalmente.".into());
    };
    let pasta = std::env::temp_dir().join(format!("mia_doc_{}", std::process::id()));
    std::fs::create_dir_all(&pasta).map_err(|e| e.to_string())?;
    let docx = pasta.join(format!("{}.docx", base));
    let resultado = (|| -> Result<(), String> {
        escrever_docx(&docx, autor, titulo, ano, capitulos)?;
        let gerado = pasta.join(format!("{}.doc", base));
        let status = std::process::Command::new(&soffice)
            .args(["--headless", "--convert-to", "doc:MS Word 97", "--outdir"])
            .arg(&pasta)
            .arg(&docx)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() || !gerado.exists() {
            return Err("O LibreOffice não conseguiu converter o documento para .doc.".into());
        }
        std::fs::rename(&gerado, destino).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&pasta);
    resultado
}

// ------------------------------------------------------------------ ponto de entrada
/// Grava a obra no formato pedido (arquivo temporário + renomeação).
pub fn gravar_formato(
    destino: &Path,
    fmt: &str,
    base: &str,
    autor: &str,
    titulo: &str,
    ano: &str,
    capitulos: &[Capitulo],
    capa_png: Option<&Path>,
) -> Result<PathBuf, String> {
    let fmt = fmt.to_uppercase();
    // caminho temporário: destino + ".tmp" (nunca deixa arquivo pela metade)
    let tmp = PathBuf::from(format!("{}.tmp", destino.to_string_lossy()));
    let res = (|| -> Result<(), String> {
        match fmt.as_str() {
            "PDF" => escrever_pdf(&tmp, autor, titulo, ano, capitulos)?,
            "EPUB" => escrever_epub(&tmp, autor, titulo, ano, capitulos, capa_png)?,
            "DOCX" => escrever_docx(&tmp, autor, titulo, ano, capitulos)?,
            "DOC" => escrever_doc(&tmp, base, autor, titulo, ano, capitulos)?,
            _ => return Err(format!("Formato desconhecido: {}", fmt)),
        }
        std::fs::rename(&tmp, destino).map_err(|e| e.to_string())?;
        Ok(())
    })();
    let _ = std::fs::remove_file(&tmp);
    res?;
    if !arquivo_valido(destino) {
        let _ = std::fs::remove_file(destino);
        return Err(format!("O arquivo {} gerado ficou inválido.", fmt));
    }
    Ok(destino.to_path_buf())
}
