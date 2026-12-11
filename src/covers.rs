//! Capas: normalização, extração do PDF, download da web e capa construtivista gerada.
use crate::http;
use crate::paths;
use ab_glyph::{Font, ScaleFont};
use image::{DynamicImage, Rgb, RgbImage};
use imageproc::drawing::{draw_polygon_mut, draw_text_mut};
use imageproc::point::Point;
use std::path::{Path, PathBuf};

pub const CAPA_W: u32 = 471;
pub const CAPA_H: u32 = 660;
const VERMELHO: Rgb<u8> = Rgb([0xD0, 0x00, 0x00]);
const VERMELHO_ESCURO: Rgb<u8> = Rgb([0x6E, 0x00, 0x00]);
const CREME: Rgb<u8> = Rgb([0xF2, 0xED, 0xE4]);
const TINTA: Rgb<u8> = Rgb([0x0D, 0x0D, 0x10]);
const CINZA: Rgb<u8> = Rgb([0x8A, 0x8A, 0x93]);

fn fonte() -> Option<ab_glyph::FontArc> {
    static FONTE: std::sync::OnceLock<Option<ab_glyph::FontArc>> = std::sync::OnceLock::new();
    FONTE
        .get_or_init(|| {
            for p in [r"C:\Windows\Fonts\arialbd.ttf", r"C:\Windows\Fonts\arial.ttf"] {
                if let Ok(bytes) = std::fs::read(p) {
                    if let Ok(f) = ab_glyph::FontArc::try_from_vec(bytes) {
                        return Some(f);
                    }
                }
            }
            None
        })
        .clone()
}

/// Resolução das capas: multiplicador 1–6 sobre o design base 471×660
/// (3x≈FHD 1413×1980, 4x≈2.5K 1884×2640, 5x≈3K 2355×3300, 6x≈4K retrato 2826×3960).
pub fn dimensoes_capa() -> (u32, u32) {
    let cfg = crate::config::carregar_ui_config();
    let escala = crate::config::get_usize(&cfg, "capa_escala", 3).clamp(1, 6) as u32;
    (CAPA_W * escala, CAPA_H * escala)
}

/// Garante capa no tamanho configurado, com crop central preservando proporção.
pub fn normalizar_capa(caminho: &Path) -> bool {
    let (w, h) = dimensoes_capa();
    let Ok(img) = image::open(caminho) else { return false };
    if img.width() == w && img.height() == h {
        return true;
    }
    let recortada = cover_fit(&img.to_rgb8(), w, h);
    recortada.save(caminho).is_ok()
}

fn cover_fit(img: &RgbImage, w: u32, h: u32) -> RgbImage {
    let (iw, ih) = img.dimensions();
    let escala = (w as f64 / iw as f64).max(h as f64 / ih as f64);
    let nw = ((iw as f64 * escala).round() as u32).max(1);
    let nh = ((ih as f64 * escala).round() as u32).max(1);
    let redimensionada = image::imageops::resize(img, nw, nh, image::imageops::FilterType::Lanczos3);
    let x = (nw.saturating_sub(w)) / 2;
    let y = (nh.saturating_sub(h)) / 2;
    image::imageops::crop_imm(&redimensionada, x, y, w, h).to_image()
}

/// Pontos de uma estrela de `n` pontas (raio externo r1, interno r2).
fn estrela(cx: i32, cy: i32, r1: i32, r2: i32, n: usize) -> Vec<Point<i32>> {
    (0..n * 2)
        .map(|i| {
            let ang = std::f64::consts::PI * i as f64 / n as f64 - std::f64::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { r1 } else { r2 };
            Point::new(cx + (r as f64 * ang.cos()) as i32, cy + (r as f64 * ang.sin()) as i32)
        })
        .collect()
}

/// Largura medida do texto em pixels (fonte Arial bold ~0.58em por caractere médio).
fn medir_largura(fonte: &ab_glyph::FontArc, escala: f32, texto: &str) -> f32 {
    let sf = fonte.as_scaled(escala);
    texto
        .chars()
        .map(|c| sf.h_advance(sf.scaled_glyph(c).id))
        .sum()
}

/// Quebra texto por largura real medida, não por contagem de caracteres.
fn wrap_largura(texto: &str, fonte: &ab_glyph::FontArc, escala: f32, max_w: f32) -> Vec<String> {
    let mut linhas = Vec::new();
    let mut atual = String::new();
    for palavra in texto.split_whitespace() {
        let candidato = if atual.is_empty() {
            palavra.to_string()
        } else {
            format!("{} {}", atual, palavra)
        };
        if medir_largura(fonte, escala, &candidato) > max_w && !atual.is_empty() {
            linhas.push(std::mem::take(&mut atual));
            atual = palavra.to_string();
        } else {
            atual = candidato;
        }
    }
    if !atual.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// Desenha texto centralizado horizontalmente em (cx, y).
fn texto_centralizado(img: &mut RgbImage, cor: Rgb<u8>, cx: i32, y: i32, escala: f32, fonte: &ab_glyph::FontArc, texto: &str) {
    let w_txt = medir_largura(fonte, escala, texto);
    let x = cx - (w_txt / 2.0).round() as i32;
    draw_text_mut(img, cor, x, y, escala, fonte, texto);
}

/// Desenha texto alinhado à direita, terminando em `right_x`.
fn texto_direita(img: &mut RgbImage, cor: Rgb<u8>, right_x: i32, y: i32, escala: f32, fonte: &ab_glyph::FontArc, texto: &str) {
    let w_txt = medir_largura(fonte, escala, texto);
    let x = right_x - w_txt.round() as i32;
    draw_text_mut(img, cor, x, y, escala, fonte, texto);
}

/// Capa construtivista moderna (pôster revolucionário): tipografia medida,
/// auto-fit do título, disco vermelho, faixas diagonais, halftone e estrela.
pub fn gerar_capa_construtivista(autor: &str, titulo: &str, ano: &str, caminho_saida: &Path) -> Result<PathBuf, String> {
    let (w, h) = dimensoes_capa();
    let k = w as f32 / CAPA_W as f32;
    let sx = |v: i32| (v as f32 * k).round() as i32;
    let mut img = RgbImage::from_pixel(w, h, TINTA);

    // ---- composição geométrica ----

    // pontilhado halftone: grade com pontos maiores concentrados no topo
    let passo = (16.0 * k).round().max(5.0) as usize;
    for y in ((14.0 * k) as usize..h as usize).step_by(passo) {
        for x in ((14.0 * k) as usize..w as usize).step_by(passo) {
            // pontos menores conforme desce (gradiente sutil)
            let fy = y as f32 / h as f32;
            let r = ((1.6 - fy * 1.1) * k).round().max(0.0) as i32;
            if r > 0 {
                imageproc::drawing::draw_filled_circle_mut(&mut img, (x as i32, y as i32), r, Rgb([0x18, 0x18, 0x1E]));
            }
        }
    }

    // faixa diagonal vermelha cortando o topo (paralelogramo)
    draw_polygon_mut(
        &mut img,
        &[
            Point::new(0, sx(64)),
            Point::new(w as i32, 0),
            Point::new(w as i32, sx(96)),
            Point::new(0, sx(160)),
        ],
        VERMELHO,
    );
    // filete creme sobre a faixa vermelha
    draw_polygon_mut(
        &mut img,
        &[
            Point::new(0, sx(66)),
            Point::new(w as i32, sx(4)),
            Point::new(w as i32, sx(8)),
            Point::new(0, sx(72)),
        ],
        CREME,
    );

    // grande disco vermelho com anel creme (sol do pôster)
    imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(CAPA_W as i32 - 60), sx(170)), sx(100), VERMELHO);
    imageproc::drawing::draw_hollow_circle_mut(&mut img, (sx(CAPA_W as i32 - 60), sx(170)), sx(104), CREME);

    // segundo disco menor atrás (profundidade)
    imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(CAPA_W as i32 - 190), sx(120)), sx(46), VERMELHO_ESCURO);

    // faixa diagonal escura cruzando a metade inferior
    draw_polygon_mut(
        &mut img,
        &[
            Point::new(0, sx(566)),
            Point::new(w as i32, sx(452)),
            Point::new(w as i32, sx(502)),
            Point::new(0, sx(620)),
        ],
        VERMELHO_ESCURO,
    );

    // moldura dupla fina
    draw_rect_borda(&mut img, sx(14) as u32, sx(14) as u32, w - sx(14) as u32, h - sx(14) as u32, CREME, (2.0 * k).round().max(1.0) as u32);
    draw_rect_linha(&mut img, sx(20) as u32, sx(20) as u32, w - sx(20) as u32, h - sx(20) as u32, Rgb([0x3A, 0x3A, 0x44]));

    // estrela revolucionária no canto superior esquerdo
    draw_polygon_mut(&mut img, &estrela(sx(52), sx(64), sx(24), sx(10), 5), VERMELHO);

    if let Some(fonte) = fonte() {
        // ---- tipografia com medida real ----

        // cabeçalho da editora (letterspaced manual)
        let header = "M I A   //   A R Q U I V O   R E V O L U C I O N Á R I O";
        texto_centralizado(&mut img, CINZA, w as i32 / 2, sx(52), 11.0 * k, &fonte, header);

        // linha divisória sob o cabeçalho
        imageproc::drawing::draw_line_segment_mut(
            &mut img,
            (sx(120) as f32, sx(72) as f32),
            ((w as i32 - sx(120)) as f32, sx(72) as f32),
            Rgb([0x3A, 0x3A, 0x44]),
        );

        // ---- título: auto-fit — diminui a fonte até caber na largura útil ----
        let margem_txt = sx(44);
        let max_w = (w as i32 - margem_txt * 2) as f32;
        let titulo_upper = titulo.to_uppercase();
        let mut escala_t = 36.0 * k;
        let mut linhas: Vec<String> = Vec::new();
        loop {
            linhas = wrap_largura(&titulo_upper, &fonte, escala_t, max_w);
            let cabe = linhas.len() <= 6
                && linhas.iter().all(|l| medir_largura(&fonte, escala_t, l) <= max_w);
            if cabe || escala_t <= 14.0 * k {
                break;
            }
            escala_t *= 0.93;
        }
        // bloco de título centralizado verticalmente (centro da capa)
        let altura_bloco = linhas.len() as f32 * escala_t * 1.15;
        let mut y = sx(CAPA_H as i32 / 2) - (altura_bloco / 2.0) as i32;
        if y < sx(150) {
            y = sx(150);
        }
        for linha in &linhas {
            texto_centralizado(&mut img, CREME, w as i32 / 2, y, escala_t, &fonte, linha);
            y += (escala_t * 1.12).round() as i32;
        }

        // ---- rodapé: autor no canto inferior esquerdo, ano no inferior direito ----
        let autor_upper = autor.to_uppercase();
        let max_w_autor = (w as i32 - sx(150)) as f32;
        let mut escala_rodape = 16.0 * k;
        let mut linhas_autor: Vec<String> = Vec::new();
        loop {
            linhas_autor = wrap_largura(&autor_upper, &fonte, escala_rodape, max_w_autor);
            if linhas_autor.len() <= 2 || escala_rodape <= 9.0 * k {
                break;
            }
            escala_rodape *= 0.9;
        }
        let linha_h = (escala_rodape * 1.15).round() as i32;
        let y_base = h as i32 - sx(26) - escala_rodape.round() as i32;
        let n_linhas = linhas_autor.len().min(2) as i32;
        for (i, linha) in linhas_autor.iter().take(2).enumerate() {
            let y = y_base - (n_linhas - 1 - i as i32) * linha_h;
            draw_text_mut(&mut img, CREME, sx(30), y, escala_rodape, &fonte, linha);
        }
        // ano alinhado à direita, na mesma linha de base
        let ano_txt = ano.trim();
        if !ano_txt.is_empty() {
            texto_direita(&mut img, CREME, w as i32 - sx(30), y_base, escala_rodape, &fonte, &ano_txt.to_uppercase());
        }
        // filete separando o rodapé do restante da arte
        let y_filete = y_base - (n_linhas - 1) * linha_h - sx(12);
        imageproc::drawing::draw_line_segment_mut(
            &mut img,
            (sx(30) as f32, y_filete as f32),
            ((w as i32 - sx(30)) as f32, y_filete as f32),
            Rgb([0x3A, 0x3A, 0x44]),
        );
    }

    DynamicImage::ImageRgb8(img).save(caminho_saida).map_err(|e| e.to_string())?;
    let _ = normalizar_capa(caminho_saida);
    Ok(caminho_saida.to_path_buf())
}

fn draw_rect_borda(img: &mut RgbImage, x1: u32, y1: u32, x2: u32, y2: u32, cor: Rgb<u8>, esp: u32) {
    for i in 0..esp {
        let (a, b, c, d) = (x1 + i, y1 + i, x2.saturating_sub(i), y2.saturating_sub(i));
        if a >= c || b >= d {
            break;
        }
        draw_rect_linha(img, a, b, c, d, cor);
    }
}

fn draw_rect_linha(img: &mut RgbImage, x1: u32, y1: u32, x2: u32, y2: u32, cor: Rgb<u8>) {
    for x in x1..=x2 {
        let _ = img.put_pixel(x, y1, cor);
        let _ = img.put_pixel(x, y2, cor);
    }
    for y in y1..=y2 {
        let _ = img.put_pixel(x1, y, cor);
        let _ = img.put_pixel(x2, y, cor);
    }
}

/// Quebra de texto simples por largura estimada (aprox. 7px por caractere no tamanho dado).
fn wrap_text(texto: &str, max_chars: usize) -> Vec<String> {
    let mut linhas = Vec::new();
    let mut atual = String::new();
    for palavra in texto.split_whitespace() {
        if !atual.is_empty() && atual.chars().count() + 1 + palavra.chars().count() > max_chars {
            linhas.push(std::mem::take(&mut atual));
        }
        if !atual.is_empty() {
            atual.push(' ');
        }
        atual.push_str(palavra);
    }
    if !atual.is_empty() {
        linhas.push(atual);
    }
    linhas
}

/// Extrai a primeira página do PDF como PNG (precisa de renderizador; aqui fica de fora
/// por ora — a capa cai para a imagem web ou a construtivista).
pub fn tentar_extrair_capa_pdf(_caminho_pdf: &Path, _caminho_capa: &Path) -> bool {
    false
}

/// Ordem de preferência para a capa: arquivo existente > PDF local > web > construtivista.
pub fn obter_ou_baixar_capa(
    autor: &str,
    titulo: &str,
    ano: &str,
    url_capa_web: &str,
    caminho_destino: &Path,
) -> Result<PathBuf, String> {
    if caminho_destino.exists() {
        let _ = normalizar_capa(caminho_destino);
        return Ok(caminho_destino.to_path_buf());
    }

    let caminho_pdf = paths::caminho_obra(autor, ano, titulo, "PDF");
    if crate::converter::pdf_valido(&caminho_pdf) && tentar_extrair_capa_pdf(&caminho_pdf, caminho_destino) {
        return Ok(caminho_destino.to_path_buf());
    }

    if !url_capa_web.is_empty() {
        if let Ok(resp) = http::get(url_capa_web, 5) {
            if resp.status == 200 {
                if let Ok(img) = image::load_from_memory(&resp.bytes) {
                    let (dw, dh) = dimensoes_capa();
                    let recortada = cover_fit(&img.to_rgb8(), dw, dh);
                    if recortada.save(caminho_destino).is_ok() {
                        return Ok(caminho_destino.to_path_buf());
                    }
                }
            }
        }
    }

    gerar_capa_construtivista(autor, titulo, ano, caminho_destino)
}

/// Garante que as pastas de destino das capas existem.
pub fn garantir_pastas() {
    let _ = std::fs::create_dir_all(paths::pasta_capas());
    for f in paths::FORMATOS {
        let _ = std::fs::create_dir_all(paths::pasta_formato(f));
    }
}
