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

fn fonte() -> Option<ab_glyph::FontArc> {
    static FONTE: std::sync::OnceLock<Option<ab_glyph::FontArc>> = std::sync::OnceLock::new();
    FONTE
        .get_or_init(|| {
            // Bebas Neue (OFL) embutida: mesma tipografia de cartaz da interface.
            ab_glyph::FontArc::try_from_vec(
                include_bytes!("../assets/fonts/BebasNeue-Regular.ttf").to_vec(),
            )
            .ok()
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

/// Retângulo preenchido (coordenadas inclusivas).
fn rect_cheio(img: &mut RgbImage, x1: i32, y1: i32, x2: i32, y2: i32, cor: Rgb<u8>) {
    if x2 <= x1 || y2 <= y1 {
        return;
    }
    draw_polygon_mut(
        img,
        &[
            Point::new(x1, y1),
            Point::new(x2, y1),
            Point::new(x2, y2),
            Point::new(x1, y2),
        ],
        cor,
    );
}

/// Anel espesso: círculo externo de `cor`, miolo de `miolo`.
fn anel(img: &mut RgbImage, cx: i32, cy: i32, r_ext: i32, r_int: i32, cor: Rgb<u8>, miolo: Rgb<u8>) {
    if r_ext <= 0 {
        return;
    }
    imageproc::drawing::draw_filled_circle_mut(img, (cx, cy), r_ext, cor);
    if r_int > 0 {
        imageproc::drawing::draw_filled_circle_mut(img, (cx, cy), r_int, miolo);
    }
}

/// Capa construtivista moderna (pôster revolucionário): tipografia medida,
/// auto-fit do título, geometria variada por obra, halftone e estrela.
pub fn gerar_capa_construtivista(autor: &str, titulo: &str, ano: &str, caminho_saida: &Path) -> Result<PathBuf, String> {
    let (w, h) = dimensoes_capa();
    let k = w as f32 / CAPA_W as f32;
    let sx = |v: i32| (v as f32 * k).round() as i32;
    let wi = w as i32;
    let hi = h as i32;
    let fundo = Rgb([0x10, 0x10, 0x14]);
    let ouro = Rgb([0xFF, 0xC4, 0x00]);
    let mut img = RgbImage::from_pixel(w, h, fundo);

    // Escolhe a composição de forma estável por obra.
    let semente = autor
        .bytes()
        .chain(titulo.bytes())
        .chain(ano.bytes())
        .fold(0u32, |a, b| a.wrapping_mul(31).wrapping_add(b as u32));
    let variante = (semente % 4) as u8;

    // ---- pontilhado halftone ----
    let passo = (16.0 * k).round().max(5.0) as usize;
    let (hal_x, hal_y) = match variante {
        0 => (14usize, (46.0 * k) as usize),
        1 => ((w as usize).saturating_sub((130.0 * k) as usize), (46.0 * k) as usize),
        2 => ((w as usize).saturating_sub((140.0 * k) as usize), (h as usize).saturating_sub((150.0 * k) as usize)),
        _ => (14usize, (h as usize).saturating_sub((170.0 * k) as usize)),
    };
    for y in (hal_y..h as usize).step_by(passo) {
        for x in (hal_x..w as usize).step_by(passo) {
            let dx = (x.saturating_sub(hal_x) as f32) / (360.0 * k);
            let dy = (y.saturating_sub(hal_y) as f32) / (520.0 * k);
            let dist = (dx * dx + dy * dy).sqrt();
            let r = ((1.0 - dist) * 2.2 * k).round();
            if r >= 1.0 {
                imageproc::drawing::draw_filled_circle_mut(
                    &mut img,
                    (x as i32, y as i32),
                    r as i32,
                    Rgb([0x20, 0x20, 0x28]),
                );
            }
        }
    }

    // ---- composição geométrica (4 cartazes) ----
    match variante {
        0 => {
            // "Sol": faixa vermelha no topo, grande disco e faixa inferior.
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, sx(60)), Point::new(wi, sx(30)), Point::new(wi, sx(112)), Point::new(0, sx(142))],
                VERMELHO,
            );
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, sx(66)), Point::new(wi, sx(36)), Point::new(wi, sx(42)), Point::new(0, sx(72))],
                CREME,
            );
            let cx = sx(392);
            let cy = sx(208);
            anel(&mut img, cx, cy, sx(104), sx(98), CREME, VERMELHO);
            imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(276), sx(158)), sx(42), VERMELHO_ESCURO);
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, sx(516)), Point::new(wi, sx(432)), Point::new(wi, sx(486)), Point::new(0, sx(570))],
                VERMELHO_ESCURO,
            );
            draw_polygon_mut(&mut img, &estrela(sx(46), sx(82), sx(22), sx(9), 5), VERMELHO);
        }
        1 => {
            // "Cunha": triângulo vermelho, anel dourado e diagonais.
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, sx(46)), Point::new(sx(282), sx(46)), Point::new(0, sx(326))],
                VERMELHO,
            );
            draw_polygon_mut(
                &mut img,
                &[
                    Point::new(0, sx(326)),
                    Point::new(sx(282), sx(46)),
                    Point::new(sx(304), sx(46)),
                    Point::new(0, sx(360)),
                ],
                CREME,
            );
            anel(&mut img, sx(362), sx(178), sx(78), sx(70), CREME, fundo);
            imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(362), sx(178)), sx(40), VERMELHO);
            rect_cheio(&mut img, sx(436), sx(418), sx(448), sx(474), ouro);
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, hi), Point::new(0, sx(520)), Point::new(sx(190), hi)],
                VERMELHO_ESCURO,
            );
            for i in 0..3 {
                imageproc::drawing::draw_line_segment_mut(
                    &mut img,
                    ((sx(246 + i * 34)) as f32, sx(520) as f32),
                    ((sx(406 + i * 12)) as f32, sx(390) as f32),
                    Rgb([0x8A, 0x8A, 0x93]),
                );
            }
            draw_polygon_mut(&mut img, &estrela(sx(430), sx(76), sx(20), sx(8), 5), ouro);
        }
        2 => {
            // "Coluna": barra vermelha lateral, círculo vazado e cunha inferior.
            rect_cheio(&mut img, 0, sx(40), sx(112), hi, VERMELHO);
            for i in 0..6 {
                let y = sx(112 + i * 88);
                rect_cheio(&mut img, 0, y, sx(112), y + sx(7), fundo);
            }
            anel(&mut img, sx(360), sx(186), sx(98), sx(90), CREME, fundo);
            imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(360), sx(186)), sx(48), VERMELHO);
            imageproc::drawing::draw_filled_circle_mut(&mut img, (sx(360), sx(186)), sx(24), ouro);
            draw_polygon_mut(
                &mut img,
                &[Point::new(sx(112), sx(432)), Point::new(wi, sx(400)), Point::new(wi, sx(438)), Point::new(sx(112), sx(470))],
                VERMELHO_ESCURO,
            );
            draw_polygon_mut(
                &mut img,
                &[Point::new(wi, hi), Point::new(wi, sx(524)), Point::new(sx(262), hi)],
                VERMELHO,
            );
            draw_polygon_mut(&mut img, &estrela(sx(430), sx(78), sx(19), sx(8), 5), CREME);
        }
        _ => {
            // "Alvo": arcos concêntricos, cunha vermelha e faixa inferior.
            draw_polygon_mut(
                &mut img,
                &[Point::new(0, sx(116)), Point::new(sx(196), sx(226)), Point::new(0, sx(336))],
                VERMELHO,
            );
            anel(&mut img, sx(360), sx(228), sx(154), sx(146), CREME, fundo);
            anel(&mut img, sx(360), sx(228), sx(116), sx(108), ouro, fundo);
            anel(&mut img, sx(360), sx(228), sx(82), sx(40), VERMELHO, CREME);
            rect_cheio(&mut img, 0, sx(390), sx(150), sx(397), CREME);
            rect_cheio(&mut img, 0, sx(528), wi, sx(546), VERMELHO_ESCURO);
            rect_cheio(&mut img, 0, sx(552), sx(120), sx(558), ouro);
            draw_polygon_mut(&mut img, &estrela(sx(48), sx(84), sx(21), sx(9), 5), ouro);
        }
    }

    // Faixas escuras de cabeçalho e rodapé (legibilidade tipográfica).
    rect_cheio(&mut img, 0, 0, wi, sx(40), fundo);
    rect_cheio(&mut img, 0, hi - sx(86), wi, hi, fundo);
    imageproc::drawing::draw_line_segment_mut(
        &mut img,
        (0.0, sx(40) as f32),
        (wi as f32, sx(40) as f32),
        Rgb([0x38, 0x38, 0x42]),
    );
    imageproc::drawing::draw_line_segment_mut(
        &mut img,
        (0.0, (hi - sx(86)) as f32),
        (wi as f32, (hi - sx(86)) as f32),
        Rgb([0x38, 0x38, 0x42]),
    );

    // Moldura dupla fina (sobre as faixas, formando o passe-partout).
    draw_rect_borda(&mut img, sx(14) as u32, sx(14) as u32, w - sx(14) as u32, h - sx(14) as u32, CREME, (2.0 * k).round().max(1.0) as u32);
    draw_rect_linha(&mut img, sx(20) as u32, sx(20) as u32, w - sx(20) as u32, h - sx(20) as u32, Rgb([0x3A, 0x3A, 0x44]));

    if let Some(fonte) = fonte() {
        // ---- cabeçalho ----
        let header = "M I A   //   A R Q U I V O   R E V O L U C I O N Á R I O";
        texto_centralizado(&mut img, CREME, wi / 2, sx(17), 10.5 * k, &fonte, header);
        let numero = format!("Nº 0{}", variante + 1);
        texto_direita(&mut img, Rgb([0x8A, 0x8A, 0x93]), wi - sx(26), sx(18), 8.0 * k, &fonte, &numero);

        // ---- título: auto-fit — diminui a fonte até caber na largura útil ----
        let titulo_cx = if variante == 2 { sx(292) } else { wi / 2 };
        let margem_l = if variante == 2 { sx(126) } else { sx(38) };
        let max_w = (wi - margem_l - sx(38)) as f32;
        let titulo_upper = titulo.to_uppercase();
        let mut escala_t = 56.0 * k;
        let mut linhas: Vec<String> = wrap_largura(&titulo_upper, &fonte, escala_t, max_w);
        loop {
            let cabe = linhas.len() <= 7
                && linhas.iter().all(|l| medir_largura(&fonte, escala_t, l) <= max_w);
            if cabe || escala_t <= 14.0 * k {
                break;
            }
            escala_t *= 0.93;
            linhas = wrap_largura(&titulo_upper, &fonte, escala_t, max_w);
        }
        let passo_linha = (escala_t * 0.94).round() as i32;
        let altura_bloco = (linhas.len() as i32 - 1) * passo_linha + (escala_t * 0.82).round() as i32;
        let centro_y = (sx(48) + (hi - sx(92))) / 2 + sx(10);
        let mut y = centro_y - altura_bloco / 2;
        let menor_y = sx(52);
        if y < menor_y {
            y = menor_y;
        }
        for linha in &linhas {
            // Sombra dura deslocada (offset de impressão) + creme.
            let w_linha = medir_largura(&fonte, escala_t, linha);
            let x = titulo_cx - (w_linha / 2.0).round() as i32;
            draw_text_mut(&mut img, Rgb([0x00, 0x00, 0x00]), x + sx(3), y + sx(3), escala_t, &fonte, linha);
            draw_text_mut(&mut img, CREME, x, y, escala_t, &fonte, linha);
            y += passo_linha;
        }

        // ---- rodapé: autor no canto inferior esquerdo, ano no inferior direito ----
        let autor_upper = autor.to_uppercase();
        let max_w_autor = (wi - sx(160)) as f32;
        let mut escala_rodape = 18.0 * k;
        let mut linhas_autor: Vec<String> = wrap_largura(&autor_upper, &fonte, escala_rodape, max_w_autor);
        loop {
            if linhas_autor.len() <= 2 || escala_rodape <= 9.0 * k {
                break;
            }
            escala_rodape *= 0.9;
            linhas_autor = wrap_largura(&autor_upper, &fonte, escala_rodape, max_w_autor);
        }
        let linha_h = (escala_rodape * 0.98).round() as i32;
        let y_base = hi - sx(20) - escala_rodape.round() as i32;
        let n_linhas = linhas_autor.len().min(2) as i32;
        for (i, linha) in linhas_autor.iter().take(2).enumerate() {
            let y = y_base - (n_linhas - 1 - i as i32) * linha_h;
            draw_text_mut(&mut img, CREME, sx(30), y, escala_rodape, &fonte, linha);
        }
        let ano_txt = ano.trim();
        if !ano_txt.is_empty() {
            texto_direita(&mut img, ouro, wi - sx(30), y_base, escala_rodape, &fonte, &ano_txt.to_uppercase());
        }
        let y_filete = y_base - (n_linhas - 1) * linha_h - sx(8);
        imageproc::drawing::draw_line_segment_mut(
            &mut img,
            (sx(30) as f32, y_filete as f32),
            ((wi - sx(30)) as f32, y_filete as f32),
            Rgb([0x4A, 0x4A, 0x55]),
        );
        // Micro-rótulo da série no alto do rodapé.
        draw_text_mut(
            &mut img,
            Rgb([0x8A, 0x8A, 0x93]),
            sx(30),
            hi - sx(82),
            9.0 * k,
            &fonte,
            "SÉRIE CARTAZ  //  ARQUIVO MIA",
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

fn capa_gerada_antiga(caminho: &Path) -> bool {
    let Ok(img) = image::open(caminho) else { return false };
    let img = img.to_rgb8();
    let (w, h) = img.dimensions();
    if w < 10 || h < 10 {
        return false;
    }
    // Cantos inferior esquerdo/direito e superior esquerdo com a tinta das
    // gerações anteriores (#0D0D10 e #101014; o topo direito antigo era
    // coberto pela faixa vermelha). Capas da web não passam nesse teste.
    let tinta = |p: &image::Rgb<u8>| {
        (p[0] == 0x0D && p[1] == 0x0D && p[2] == 0x10)
            || (p[0] == 0x10 && p[1] == 0x10 && p[2] == 0x14)
    };
    [(2u32, 2u32), (2, h - 3), (w - 3, h - 3)]
        .iter()
        .all(|&(x, y)| tinta(img.get_pixel(x, y)))
}

/// Regenera uma única vez as capas geradas pela arte antiga (mantém capas
/// baixadas da web intactas). Retorna as chaves das capas refeitas.
pub fn migrar_capas_geradas() -> Vec<String> {
    let mut cfg = crate::config::carregar_config();
    let versao = crate::config::get_usize(&cfg, "capas_arte_versao", 1);
    if versao >= 3 {
        return Vec::new();
    }
    let obras = crate::db::consultar(
        "SELECT id, autor, titulo, ano, url, capa_url FROM obras",
        &[],
    )
    .unwrap_or_default();
    let mut refeitas = Vec::new();
    for o in obras {
        let caminho = paths::caminho_capa_obra(&o.autor, &o.ano, &o.titulo);
        if caminho.exists() && capa_gerada_antiga(&caminho) {
            if gerar_capa_construtivista(&o.autor, &o.titulo, &o.ano, &caminho).is_ok() {
                refeitas.push(format!("{}|{}|{}", o.autor, o.ano, o.titulo));
            }
        }
    }
    cfg.insert("capas_arte_versao".into(), serde_json::json!(3));
    crate::config::salvar_config(&cfg);
    refeitas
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
