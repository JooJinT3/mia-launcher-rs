//! MIA Launcher — Neon Minimalist Library Interface
use crate::config::*;
use crate::covers;
use crate::credentials;
use crate::db;
use crate::kindle::{self};
use crate::model::{Aba, CardObra, Msg, Sugestao};
use crate::paths;
use crate::site;
use crate::som;
use crate::text::*;
use crate::theme::Tema;
use crate::updater;
use crate::works::{self};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use fastrand::Rng;

// ------------------------------------------------------------------ data structures

// ------------------------------------------------------------------ APP STATE
const POR_PAGINA: usize = 20;

pub struct MiaApp {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tema: Tema,
    
    autores: HashMap<String, String>,
    autores_carregando: bool,
    aba: Aba,
    formato: String,
    filtro_autor: String,
    filtro_ano: String,
    anos_autor: Vec<String>,
    filtro_titulo: String,
    busca_global: String,
    titulos_cache: Option<Vec<(String, String)>>,
    sugestao_aberta: std::collections::HashSet<Sugestao>,
    sugestao_hover: Option<Sugestao>,
    autor_selecionado: Option<String>,
    obras: Vec<CardObra>,
    pagina: usize,
    titulo_topo: String,
    subtitulo: String,
    
    capas: HashMap<String, egui::TextureHandle>,
    capas_pedidas: std::collections::HashSet<String>,
    
    sync_pendente: Option<Arc<AtomicBool>>,
    sync_fim_pendente: bool,
    indice_pendente: Option<Arc<AtomicBool>>,
    stats: (i64, i64),
    
    janela_kindle: bool,
    janela_ui: bool,
    janela_erro: Option<String>,
    janela_ok: Option<String>,
    repo_github: String,
    verificando_update: bool,
    update_check_manual: bool,
    update_disponivel: Option<updater::Release>,
    update_progresso: Option<(u64, u64)>,
    update_baixado: bool,
    update_auto: bool,
    update_auto_feito: bool,
    janela_update: bool,
    janela_confirmar: Option<(String, Box<dyn FnOnce(&mut Self) + Send>)>,
    janela_kindle_envio: Option<(CardObra, Option<PathBuf>)>,
    capa_escala: u32,
    
    k_kindle_email: String,
    k_smtp_email: String,
    k_provedor: String,
    k_servidor: String,
    k_porta: u16,
    k_smtp_senha: String,
    k_lembrar: bool,
    
    atividade: Option<(String, f32)>,
    
    // Neon background animation
    bg_time: f64,
    bg_lines: Vec<NeonLine>,
    bg_grid_offset: f32,

    // Estado de UI (não persistido)
    foco_busca: bool,
    sidebar_recolhida: bool,
    tempo_pagina: f64,
}

/// Fontes embutidas (OFL): Bebas Neue para títulos/cartaz e IBM Plex Mono
/// para dados técnicos e metadados.
fn instalar_fontes(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    fonts.font_data.insert(
        "mia_display".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/BebasNeue-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "mia_mono".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-Regular.ttf"
        ))),
    );
    fonts.font_data.insert(
        "mia_mono_sb".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../assets/fonts/IBMPlexMono-SemiBold.ttf"
        ))),
    );

    // Monospace: Plex Mono na frente (fallback para os símbolos do egui).
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(0, "mia_mono".into());
    fonts
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .insert(1, "mia_mono_sb".into());

    // Família "display" (cartaz) com fallback para a proporcional padrão.
    let fallback: Vec<String> = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let mut display = vec!["mia_display".to_string()];
    display.extend(fallback);
    fonts
        .families
        .insert(egui::FontFamily::Name("display".into()), display);

    ctx.set_fonts(fonts);
}

fn fonte_display(t: f32) -> egui::FontId {
    egui::FontId::new(t, egui::FontFamily::Name("display".into()))
}

fn fonte_mono(t: f32) -> egui::FontId {
    egui::FontId::new(t, egui::FontFamily::Monospace)
}

#[derive(Clone)]
struct NeonLine {
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    speed: f32,
    color: egui::Color32,
    alpha: f32,
}

impl MiaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = channel();
        let cfg = carregar_config();
        let formato = get_str(&cfg, "formato").to_uppercase();
        let formato = if crate::converter::FORMATOS.contains(&formato.as_str()) { formato } else { "PDF".into() };
        let ui_cfg = carregar_ui_config();
        let tema = Tema::de_config(&ui_cfg);
        instalar_fontes(&cc.egui_ctx);
        aplicar_visuals(&cc.egui_ctx, &tema);
        
        // Initialize neon background lines
        let mut rng = Rng::new();
        let mut bg_lines = Vec::new();
        for _ in 0..12 {
            bg_lines.push(NeonLine {
                x: rng.f32() * 1920.0,
                y: rng.f32() * 1080.0,
                angle: rng.f32() * std::f32::consts::TAU,
                length: 80.0 + rng.f32() * 200.0,
                speed: 0.5 + rng.f32() * 1.5,
                color: if rng.bool() { 
                    egui::Color32::from_rgb(0xD0, 0x00, 0x00) 
                } else { 
                    egui::Color32::from_rgb(0xFF, 0xC4, 0x00) 
                },
                alpha: 0.02 + rng.f32() * 0.05,
            });
        }
        
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            tema,
            autores: HashMap::new(),
            autores_carregando: true,
            aba: Aba::Catalogo,
            formato,
            filtro_autor: String::new(),
            filtro_ano: String::new(),
            anos_autor: Vec::new(),
            filtro_titulo: String::new(),
            busca_global: String::new(),
            titulos_cache: None,
            sugestao_aberta: std::collections::HashSet::new(),
            sugestao_hover: None,
            autor_selecionado: None,
            obras: Vec::new(),
            pagina: 0,
            titulo_topo: "MIA".into(),
            subtitulo: "Arquivo Revolucionário".into(),
            capas: HashMap::new(),
            capas_pedidas: std::collections::HashSet::new(),
            sync_pendente: None,
            sync_fim_pendente: false,
            indice_pendente: None,
            stats: (0, 0),
            janela_kindle: false,
            janela_ui: false,
            janela_erro: None,
            janela_ok: None,
            repo_github: {
                let r = get_str(&ui_cfg, "github_repo");
                if r.is_empty() { updater::REPO_PADRAO.to_string() } else { r }
            },
            verificando_update: false,
            update_check_manual: false,
            update_disponivel: None,
            update_progresso: None,
            update_baixado: false,
            update_auto: get_bool(&ui_cfg, "update_auto", true),
            update_auto_feito: false,
            janela_update: false,
            janela_confirmar: None,
            janela_kindle_envio: None,
            capa_escala: get_usize(&ui_cfg, "capa_escala", 3).clamp(1, 6) as u32,
            k_kindle_email: String::new(),
            k_smtp_email: String::new(),
            k_provedor: "Gmail".into(),
            k_servidor: String::new(),
            k_porta: 587,
            k_smtp_senha: String::new(),
            k_lembrar: false,
            atividade: None,
            bg_time: 0.0,
            bg_lines,
            bg_grid_offset: 0.0,
            foco_busca: false,
            sidebar_recolhida: false,
            tempo_pagina: 0.0,
        };
        
        app.pedir_autores();
        app.carregar_config_kindle();
        // Atualiza em segundo plano capas geradas pela arte antiga (1x).
        app.spawn(|tx| {
            let refeitas = covers::migrar_capas_geradas();
            if !refeitas.is_empty() {
                let _ = tx.send(Msg::CapasArteAtualizada(refeitas));
            }
        });
        app
    }
    
    fn spawn<F>(&self, f: F)
    where
        F: FnOnce(Sender<Msg>) + Send + 'static,
    {
        let tx = self.tx.clone();
        std::thread::spawn(move || f(tx));
    }
    
    fn pedir_autores(&self) {
        self.spawn(|tx| {
            let autores = site::obter_autores_mia(false);
            let _ = tx.send(Msg::Autores(autores));
        });
    }
    
    fn pedir_obras_catalogo(&self) {
        let busca = self.busca_global.trim().to_string();
        let autor = self.autor_selecionado.clone();
        let ano = {
            let a = self.filtro_ano.trim();
            if a.is_empty() || a == "Todos os Anos" { None } else { Some(a.to_string()) }
        };
        let titulo_filtro = if self.filtro_titulo.trim().is_empty() {
            None
        } else {
            Some(self.filtro_titulo.trim().to_string())
        };
        let dict = self.autores.clone();
        
        if autor.is_none() && busca.is_empty() && titulo_filtro.is_none() {
            if self.tema.show_recommendations {
                self.spawn(|tx| {
                    let baixados = db::obter_livros_baixados();
                    let recs = db::recomendar_leituras(&baixados, 12);
                    if recs.is_empty() {
                        let urls: Vec<String> = db::OBRAS_INICIAIS.iter().map(|o| o.3.to_string()).collect();
                        let marcas = vec!["?"; urls.len()].join(",");
                        let params: Vec<&dyn rusqlite::ToSql> = urls.iter().map(|u| u as &dyn rusqlite::ToSql).collect();
                        let obras = db::consultar(
                            &format!("SELECT id, autor, titulo, ano, url, capa_url FROM obras WHERE url IN ({})", marcas),
                            &params,
                        ).unwrap_or_default();
                        let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
                    } else {
                        let obras: Vec<CardObra> = recs.iter().map(CardObra::de_obra).collect();
                        let _ = tx.send(Msg::Obras(obras));
                    }
                });
            }
            return;
        }
        
        // Com um autor selecionado, a busca textual fica restrita ao acervo dele.
        if let Some(autor) = autor {
            let dict = dict.clone();
            let termo = if !busca.is_empty() { Some(busca) } else { titulo_filtro };
            self.spawn(move |tx| {
                let obras = db::obras_do_autor(&autor, &dict, ano.as_deref(), termo.as_deref());
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
            return;
        }
        
        // Busca global: título (peso maior), autor e ano, com ranqueamento em Rust.
        // Não filtramos no SQL para permitir prefixo/substring e tolerância a acentos.
        if !busca.is_empty() || titulo_filtro.is_some() {
            let termo = if !busca.is_empty() { busca } else { titulo_filtro.unwrap() };
            let ano = ano.clone();
            self.spawn(move |tx| {
                let rows = db::consultar(
                    "SELECT id, autor, titulo, ano, url, capa_url FROM obras",
                    &[],
                ).unwrap_or_default();
                let mut ranqueadas: Vec<(i32, Obra)> = rows
                    .into_iter()
                    .filter(|o| ano.as_deref().map_or(true, |a| o.ano == a))
                    .filter_map(|o| {
                        pontuar_busca(&termo, &o.titulo, &o.autor, &o.ano).map(|p| (p, o))
                    })
                    .collect();
                ranqueadas.sort_by(|a, b| {
                    b.0.cmp(&a.0).then_with(|| {
                        a.1.titulo.to_lowercase().cmp(&b.1.titulo.to_lowercase())
                    })
                });
                ranqueadas.truncate(800);
                let mut obras = deduplicar_obras(ranqueadas.into_iter().map(|(_, o)| o).collect(), None);
                obras.truncate(500);
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
            return;
        }
    }
    
    fn carregar_downloads(&self) {
        self.spawn(|tx| {
            let mut cards = Vec::new();
            let todas = db::consultar("SELECT id, autor, titulo, ano, url, capa_url FROM obras", &[]).unwrap_or_default();
            let mut mapa: HashMap<String, &Obra> = HashMap::new();
            for o in &todas {
                mapa.insert(paths::nome_base(&o.autor, &o.ano, &o.titulo), o);
            }
            for fmt in paths::FORMATOS {
                let pasta = paths::pasta_formato(fmt);
                if let Ok(entradas) = std::fs::read_dir(&pasta) {
                    for e in entradas.flatten() {
                        let nome = e.file_name().to_string_lossy().to_string();
                        let ext = format!(".{}", fmt.to_lowercase());
                        if !nome.to_lowercase().ends_with(&ext) { continue; }
                        let base = nome[..nome.len() - ext.len()].to_string();
                        if let Some(obra) = mapa.get(&base) {
                            let mut card = CardObra::de_obra(obra);
                            card.fmt = Some(fmt.to_string());
                            card.caminho_local = Some(e.path());
                            cards.push(card);
                        }
                    }
                }
            }
            cards.sort_by(|a, b| a.autor.cmp(&b.autor).then_with(|| a.titulo.cmp(&b.titulo)));
            let _ = tx.send(Msg::Obras(cards));
        });
    }
    
    fn atualizar_view(&mut self) {
        match self.aba {
            Aba::Catalogo => self.pedir_obras_catalogo(),
            Aba::Downloads => self.carregar_downloads(),
        }
    }
    
    fn mudar_formato(&mut self, fmt: &str) {
        self.formato = fmt.to_string();
        let mut cfg = carregar_config();
        cfg.insert("formato".into(), serde_json::json!(fmt));
        salvar_config(&cfg);
    }
    
    /// Garante Ctrl+A / Cmd+A nas barras de busca.
    ///
    /// O `TextEdit` do egui já trata o atalho, mas alguns teclados/ambientes
    /// não enviam `modifiers.command`. Aqui também aceitamos `ctrl` e aplicamos
    /// a seleção diretamente no estado do campo.
    fn selecionar_tudo_com_ctrl_a(&self, ui: &egui::Ui, resp: &egui::Response, texto: &str) {
        if !resp.has_focus() {
            return;
        }
        let atalho = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::A)
        });
        if !atalho {
            return;
        }
        let mut estado =
            egui::TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
        estado
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all_str(texto)));
        estado.store(ui.ctx(), resp.id);
        ui.ctx().request_repaint();
    }

    fn autocomplete(&mut self, _ui: &egui::Ui, resp: &egui::Response, tipo: Sugestao) {
        // Chave = título/nome sem acento, artigos e pontuação (para comparar de forma tolerante).
        let chave_de = |s: &str| {
            let t = tokens_relevantes(s).join(" ");
            if t.is_empty() { norm(s) } else { t }
        };
        let (texto, fonte): (String, Vec<(String, String)>) = match tipo {
            Sugestao::Autor => (
                self.filtro_autor.clone(),
                self.autores
                    .keys()
                    .map(|n| (chave_de(n), n.clone()))
                    .collect(),
            ),
            Sugestao::Titulo => {
                if self.titulos_cache.is_none() {
                    let mut titulos: Vec<String> = db::consultar(
                        "SELECT id, autor, titulo, ano, url, capa_url FROM obras ORDER BY titulo",
                        &[],
                    )
                    .unwrap_or_default()
                    .into_iter()
                    .map(|o| o.titulo)
                    .collect();
                    titulos.sort();
                    titulos.dedup();
                    let cache: Vec<(String, String)> = titulos
                        .into_iter()
                        .map(|t| (chave_de(&t), t))
                        .collect();
                    self.titulos_cache = Some(cache);
                }
                (
                    self.filtro_titulo.clone(),
                    self.titulos_cache.clone().unwrap_or_default(),
                )
            }
        };
        let q = tokens_relevantes(&texto).join(" ");
        if texto.trim().chars().count() < 2 || q.is_empty() {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
            return;
        }
        let manter = resp.has_focus()
            || (self.sugestao_aberta.contains(&tipo) && self.sugestao_hover == Some(tipo));
        if !manter {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
            return;
        }
        self.sugestao_aberta.insert(tipo);

        // Ordena: igual > começa com > alguma palavra começa com > contém.
        // Assim "O Capital" vem antes de "Capitalismo" na busca "capital".
        let mut achados: Vec<(u8, usize, String)> = fonte
            .into_iter()
            .filter_map(|(chave, original)| {
                let pontos = pontuar_sugestao(&chave, &q);
                if pontos == 0 {
                    return None;
                }
                Some((pontos, chave.chars().count(), original))
            })
            .collect();
        achados.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        let achados: Vec<String> = achados.into_iter().take(60).map(|(_, _, s)| s).collect();
        if achados.is_empty() {
            return;
        }

        let id = egui::Id::unique(tipo as u8);
        let resp_rect = resp.rect;
        let _popup = egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(resp_rect.left_bottom() + egui::vec2(0.0, 4.0))
            .show(&resp.ctx, |ui| {
                ui.set_min_width(resp_rect.width());
                egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.3)))
                    .inner_margin(egui::Margin::same(6))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(300.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for nome in achados {
                                    let resp_item = ui.selectable_label(
                                        false,
                                        egui::RichText::new(&nome).size(13.0).color(self.tema.text_primary),
                                    );
                                    if resp_item.hovered() {
                                        self.sugestao_hover = Some(tipo);
                                    }
                                    if resp_item.clicked() {
                                        match tipo {
                                            Sugestao::Autor => {
                                                self.filtro_autor = nome;
                                                self.filtrar_autor();
                                            }
                                            Sugestao::Titulo => {
                                                self.filtro_titulo = nome;
                                                self.pedir_obras_catalogo();
                                            }
                                        }
                                        self.sugestao_aberta.remove(&tipo);
                                        if self.sugestao_hover == Some(tipo) {
                                            self.sugestao_hover = None;
                                        }
                                        resp.surrender_focus();
                                        ui.close();
                                    }
                                }
                            });
                    });
            });
        if !_popup.response.contains_pointer() && !resp.has_focus() {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
        }
    }
    
    fn filtrar_autor(&mut self) {
        let termo = self.filtro_autor.trim().to_string();
        if termo.is_empty() { return; }
        if self.autores.is_empty() {
            self.subtitulo = "Carregando autores...".into();
            return;
        }
        let mut candidatos: Vec<String> = self.autores.keys()
            .filter(|a| casa_busca(&termo, a))
            .cloned()
            .collect();
        candidatos.sort_by(|a, b| {
            let ea = (norm(a) == norm(&termo)) as u8;
            let eb = (norm(b) == norm(&termo)) as u8;
            eb.cmp(&ea).then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        });
        if let Some(primeiro) = candidatos.first().cloned() {
            self.autor_selecionado = Some(primeiro.clone());
            self.titulo_topo = format!("AUTOR: {}", primeiro.to_uppercase());
            self.subtitulo = "Sincronizando...".into();
            self.anos_autor.clear();
            self.filtro_ano.clear();
            let url_autor = self.autores.get(&primeiro).cloned().unwrap_or_default();
            let nomes: Vec<String> = self.autores.iter()
                .filter(|(_, u)| **u == url_autor)
                .map(|(n, _)| n.clone())
                .collect();
            let principal = nome_canonico(&nomes, &url_autor);
            let dict = self.autores.clone();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let erro = match site::carregar_obras_autor(&principal, &url_autor, &AtomicBool::new(false), &|_| {}, 40) {
                    Ok(_) => None,
                    Err(e) => Some(e.mensagem),
                };
                let obras = db::obras_do_autor(&principal, &dict, None, None);
                let anos = db::anos_do_autor(&principal, &dict);
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
                let _ = tx.send(Msg::Anos(anos));
                if let Some(e) = erro {
                    let _ = tx.send(Msg::Falha(e));
                }
            });
        } else {
            self.subtitulo = format!("Autor '{}' não encontrado", termo);
        }
    }
    
    fn processar_download(&mut self, idx: usize, fmt: &str) {
        if idx >= self.obras.len() { return; }
        let obra = self.obras[idx].clone();
        let fmt = fmt.to_uppercase();
        let tx = self.tx.clone();
        self.atividade = Some((format!("Baixando {}… ({})", obra.titulo, fmt), -1.0));
        std::thread::spawn(move || {
            match works::baixar_obra(&obra.autor, &obra.titulo, &obra.ano, &obra.url, &fmt, None) {
                Ok(_) => {
                    let _ = tx.send(Msg::DownloadOk { fmt });
                }
                Err(e) => {
                    let _ = tx.send(Msg::DownloadFalha(e.to_string()));
                }
            }
        });
    }
    
    fn arquivo_para_kindle(&self, obra: &CardObra) -> Option<PathBuf> {
        let mut mapa = std::collections::HashMap::new();
        for fmt in paths::FORMATOS {
            let p = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, fmt);
            if p.is_file() {
                mapa.insert(fmt.to_string(), p);
            }
        }
        kindle::melhor_arquivo(&mapa)
    }
    fn enviar_kindle(&mut self, idx: usize) {
        let Some(obra) = self.obras.get(idx).cloned() else { return };
        let Some(arquivo) = self.arquivo_para_kindle(&obra) else {
            self.janela_erro = Some("Baixe um arquivo antes de enviar para o Kindle.".into());
            return;
        };
        // Kindle conectado por USB tem prioridade: é instantâneo e não usa SMTP.
        // Só vale para formatos que o leitor abre sem conversão.
        let ext_usb = arquivo
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        let mut erro_usb = None;
        if kindle::EXT_USB_NATIVAS.contains(&ext_usb.as_str()) {
            if let Some(docs) = kindle::localizar_kindle_usb() {
                match kindle::copiar_para_kindle_usb(&arquivo, &docs) {
                    Ok(destino) => {
                        self.janela_ok = Some(format!(
                            "“{}” copiado para o Kindle:\n{}",
                            obra.titulo,
                            destino.display()
                        ));
                        self.atualizar_view();
                        return;
                    }
                    Err(e) => erro_usb = Some(e.to_string()),
                }
            }
        }
        if self.k_kindle_email.trim().is_empty()
            || self.k_smtp_email.trim().is_empty()
            || self.k_smtp_senha.is_empty()
            || self.k_servidor.trim().is_empty()
        {
            if let Some(e) = erro_usb {
                self.janela_erro = Some(e);
                return;
            }
            // Abre a configuração; ao salvar, o envio é retomado.
            self.janela_kindle_envio = Some((obra, Some(arquivo)));
            self.janela_kindle = true;
            return;
        }
        let kindle_email = self.k_kindle_email.trim().to_string();
        let remetente = self.k_smtp_email.trim().to_string();
        let senha = self.k_smtp_senha.clone();
        let servidor = self.k_servidor.trim().to_string();
        let porta = self.k_porta;
        let tx = self.tx.clone();
        let nome = arquivo
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| obra.titulo.clone());
        self.atividade = Some((format!("Enviando {} para o Kindle…", nome), -1.0));
        std::thread::spawn(move || {
            match kindle::enviar_por_email(&arquivo, &kindle_email, &remetente, &senha, &servidor, porta, "") {
                Ok(()) => {
                    let _ = tx.send(Msg::Ok(format!("“{}” enviado para o Kindle.", nome)));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Falha(e.to_string()));
                }
            }
        });
    }
    fn abrir_config_kindle(&mut self) { self.janela_kindle = true; }
    fn salvar_config_kindle(&mut self) {
        let mut cfg = carregar_config();
        cfg.insert("kindle_email".into(), serde_json::json!(self.k_kindle_email.trim()));
        cfg.insert("smtp_email".into(), serde_json::json!(self.k_smtp_email.trim()));
        cfg.insert("provedor".into(), serde_json::json!(self.k_provedor));
        cfg.insert("smtp_servidor".into(), serde_json::json!(self.k_servidor.trim()));
        cfg.insert("smtp_porta".into(), serde_json::json!(self.k_porta));
        cfg.insert("lembrar_senha".into(), serde_json::json!(self.k_lembrar));
        salvar_config(&cfg);

        if self.k_lembrar && !self.k_smtp_senha.is_empty() {
            if let Err(e) = credentials::guardar_senha(&self.k_smtp_email, &self.k_smtp_senha) {
                self.janela_erro = Some(e);
            }
        } else if !self.k_lembrar {
            credentials::apagar_senha(&self.k_smtp_email);
        }

        // Se o usuário clicou no botão do Kindle antes de configurar, retoma o envio.
        if let Some((obra, _arquivo)) = self.janela_kindle_envio.take() {
            if let Some(idx) = self.obras.iter().position(|o| {
                o.autor == obra.autor && o.ano == obra.ano && o.titulo == obra.titulo
            }) {
                self.enviar_kindle(idx);
            }
        }
    }
    /// Inicia a sincronização do acervo (ou cancela, se já estiver rodando).
    fn alternar_sync(&mut self) {
        if let Some(parar) = &self.sync_pendente {
            parar.store(true, Ordering::Relaxed);
            self.subtitulo = "Cancelando sincronização…".into();
            return;
        }
        if self.autores.is_empty() {
            self.janela_erro = Some(
                "O índice de autores ainda está carregando. Tente novamente em instantes.".into(),
            );
            return;
        }
        if self.indice_pendente.is_some() {
            self.janela_erro = Some(
                "A indexação rápida está em andamento. Aguarde ou cancele antes de sincronizar.".into(),
            );
            return;
        }
        let parar = Arc::new(AtomicBool::new(false));
        self.sync_pendente = Some(parar.clone());
        self.subtitulo = "Sincronizando acervo…".into();
        let autores = self.autores.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (feitos, total, falhas) = site::sincronizar_tudo(&autores, &parar, &|f, t, nome| {
                let texto = if nome.is_empty() {
                    format!("Sincronizando {f}/{t} autores…")
                } else {
                    format!("Sincronizando {f}/{t}: {nome}")
                };
                let _ = tx.send(Msg::SyncProgresso(texto));
            });
            let _ = tx.send(Msg::SyncFim(feitos, total, falhas));
        });
    }
    /// Indexa rapidamente os títulos do acervo (índices dos autores, eBooks,
    /// dicionário e seções temáticas) sem fazer a sincronização completa.
    fn alternar_indice(&mut self) {
        if let Some(parar) = &self.indice_pendente {
            parar.store(true, Ordering::Relaxed);
            self.subtitulo = "Cancelando indexação…".into();
            return;
        }
        if self.autores.is_empty() {
            self.janela_erro = Some(
                "O índice de autores ainda está carregando. Tente novamente em instantes.".into(),
            );
            return;
        }
        if self.sync_pendente.is_some() {
            self.janela_erro = Some(
                "A sincronização completa está em andamento. Aguarde ou cancele antes de indexar.".into(),
            );
            return;
        }
        let parar = Arc::new(AtomicBool::new(false));
        self.indice_pendente = Some(parar.clone());
        self.subtitulo = "Indexando títulos…".into();
        let autores = self.autores.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (obras, feitos, total, falhas) = site::indexar_acervo(&autores, &parar, &|f, t, nome| {
                let texto = if nome.is_empty() {
                    format!("Indexando {f}/{t}…")
                } else {
                    format!("Indexando {f}/{t}: {nome}")
                };
                let _ = tx.send(Msg::IndiceProgresso(texto));
            });
            let completo = !parar.load(Ordering::Relaxed) && feitos >= total;
            let _ = tx.send(Msg::IndiceFim {
                obras,
                feitos,
                total,
                falhas,
                completo,
            });
        });
    }
    /// Na primeira execução de cada versão, indexa o acervo em segundo plano
    /// quando o catálogo local ainda é pequeno (instalação nova).
    fn iniciar_indice_auto(&mut self) {
        if self.indice_pendente.is_some() || self.sync_pendente.is_some() {
            return;
        }
        let cfg = carregar_config();
        if get_str(&cfg, "indice_rapido_versao") == env!("CARGO_PKG_VERSION") {
            return;
        }
        if db::contar("SELECT COUNT(*) FROM obras") >= 300 {
            return;
        }
        self.alternar_indice();
    }
    fn pedir_capa(&mut self, obra: &CardObra) {
        let chave = format!("{}|{}|{}", obra.autor, obra.ano, obra.titulo);
        if self.capas.contains_key(&chave) || self.capas_pedidas.contains(&chave) { return; }
        self.capas_pedidas.insert(chave.clone());
        let capa_url = obra.capa_url.clone();
        let autor = obra.autor.clone();
        let titulo = obra.titulo.clone();
        let ano = obra.ano.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let destino = paths::caminho_capa_obra(&autor, &ano, &titulo);
            if let Ok(path) = covers::obter_ou_baixar_capa(&autor, &titulo, &ano, &capa_url, &destino) {
                if let Ok(img) = image::open(&path) {
                    // miniatura leve para a textura do card (a capa em disco fica em alta)
                    let miniatura = img.thumbnail(480, 900).to_rgba8();
                    let size = [miniatura.width() as usize, miniatura.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &miniatura);
                    let _ = tx.send(Msg::CapaPronta { chave, img: color_img });
                    ctx.request_repaint();
                }
            }
        });
    }
    fn pedir_capas_pagina(&mut self) {
        let start = self.pagina * POR_PAGINA;
        let end = (start + POR_PAGINA).min(self.obras.len());
        if start >= end { return; }
        let pagina: Vec<CardObra> = self.obras[start..end].to_vec();
        for obra in &pagina { self.pedir_capa(obra); }
    }
    fn carregar_config_kindle(&mut self) {
        let cfg = carregar_config();
        self.k_kindle_email = get_str(&cfg, "kindle_email");
        self.k_smtp_email = get_str(&cfg, "smtp_email");
        let provedor = get_str(&cfg, "provedor");
        self.k_provedor = if provedor.is_empty() { "Gmail".into() } else { provedor };
        self.k_servidor = get_str(&cfg, "smtp_servidor");
        if self.k_servidor.is_empty() {
            if let Some((_, srv, porta)) = kindle::presets()
                .into_iter()
                .find(|(nome, _, _)| *nome == self.k_provedor.as_str())
            {
                self.k_servidor = srv.to_string();
                self.k_porta = porta;
            }
        } else {
            self.k_porta = cfg
                .get("smtp_porta")
                .and_then(|v| v.as_u64())
                .unwrap_or(587) as u16;
        }
        self.k_lembrar = get_bool(&cfg, "lembrar_senha", false);
        if !self.k_smtp_email.is_empty() {
            self.k_smtp_senha = credentials::ler_senha(&self.k_smtp_email);
        }
    }

    /// Verifica atualizações. `manual` = true quando o usuário clica no botão;
    /// nesse caso mostramos modais de resultado. A checagem automática fica em silêncio.
    fn buscar_atualizacoes(&mut self, manual: bool) {
        if self.verificando_update {
            return;
        }
        self.verificando_update = true;
        self.update_check_manual = manual;
        if manual {
            self.subtitulo = "Verificando atualizações…".into();
        }
        let repo = self.repo_github.clone();
        self.spawn(move |tx| match updater::buscar(&repo) {
            Ok(r) => { let _ = tx.send(Msg::UpdateResultado(r)); }
            Err(e) => { let _ = tx.send(Msg::UpdateErro(e)); }
        });
    }

    fn baixar_atualizacao(&mut self) {
        let Some(rel) = self.update_disponivel.clone() else { return };
        if self.update_progresso.is_some() || self.update_baixado {
            return;
        }
        let destino = updater::destino_atualizacao();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.update_progresso = Some((0, 0));
        std::thread::spawn(move || {
            let res = updater::baixar(&rel, &destino, &|lido, total| {
                let _ = tx.send(Msg::UpdateProgresso { lido, total });
                ctx.request_repaint();
            });
            match res {
                Ok(()) => { let _ = tx.send(Msg::UpdateBaixado); }
                Err(e) => { let _ = tx.send(Msg::UpdateErro(e)); }
            }
            ctx.request_repaint();
        });
    }

    fn reiniciar_para_atualizar(&mut self, ctx: &egui::Context) {
        if !self.update_baixado {
            return;
        }
        let novo = updater::destino_atualizacao();
        if !novo.exists() {
            self.update_baixado = false;
            self.janela_erro = Some(
                "O arquivo da atualização não foi encontrado ao lado do executável.\n\
                 Baixe novamente e aguarde a barra chegar a 100%."
                    .into(),
            );
            return;
        }
        // Guarda a tag que está sendo aplicada: na próxima abertura main.rs troca
        // o .exe e usa essa tag para não anunciar a mesma versão de novo.
        if let Some(rel) = &self.update_disponivel {
            let mut cfg = carregar_ui_config();
            cfg.insert("update_pendente".into(), serde_json::json!(rel.tag));
            salvar_ui_config(&cfg);
        }
        match updater::aplicar_e_reiniciar(&novo) {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.janela_erro = Some(e);
            }
        }
    }

    /// Bloco de atualização (usado nas Configurações e na janela de aviso).
    fn ui_atualizacao(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(format!("Versão atual: v{}", updater::versao_atual()))
                .size(11.0)
                .color(self.tema.text_secondary),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Repositório:")
                    .size(11.0)
                    .color(self.tema.text_secondary),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.repo_github)
                    .hint_text("usuario/repo")
                    .desired_width(190.0)
                    .font(egui::FontId::proportional(11.0)),
            );
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.update_auto, "Verificar atualizações ao abrir o app");
        ui.add_space(6.0);
        if ui
            .add(self.neon_button(
                if self.verificando_update { "Verificando…" } else { "Verificar atualizações" },
                false,
                false,
            ))
            .clicked()
            && !self.verificando_update
        {
            self.buscar_atualizacoes(true);
        }
        let Some(rel) = self.update_disponivel.clone() else { return };
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("Nova versão disponível: {}", rel.tag))
                .size(12.0)
                .strong()
                .color(self.tema.neon_magenta),
        );
        let notas = rel.notas.trim();
        if !notas.is_empty() {
            let resumo: String = notas.chars().take(700).collect();
            let resumo = if notas.chars().count() > 700 {
                format!("{resumo}…")
            } else {
                resumo
            };
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(resumo)
                    .size(10.0)
                    .color(self.tema.text_muted),
            );
        }
        ui.add_space(4.0);
        if let Some((lido, total)) = self.update_progresso {
            let frac = if total > 0 {
                (lido as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let texto = if total > 0 {
                format!("{:.1} MB de {:.1} MB", lido as f32 / 1e6, total as f32 / 1e6)
            } else {
                format!("{:.1} MB", lido as f32 / 1e6)
            };
            ui.add(
                egui::ProgressBar::new(frac)
                    .text(texto)
                    .desired_height(18.0)
                    .fill(self.tema.neon_cyan),
            );
            ui.label(
                egui::RichText::new("Baixando a atualização… o app não precisa do navegador.")
                    .size(10.0)
                    .color(self.tema.text_muted),
            );
        } else if self.update_baixado {
            ui.label(
                egui::RichText::new("Atualização baixada e pronta para aplicar.")
                    .size(11.0)
                    .color(self.tema.neon_green),
            );
            ui.add_space(4.0);
            if ui
                .add(self.neon_button("Reiniciar e atualizar", true, false))
                .clicked()
            {
                self.reiniciar_para_atualizar(ui.ctx());
            }
        } else if ui
            .add(self.neon_button("Baixar e atualizar", true, false))
            .clicked()
        {
            self.baixar_atualizacao();
        }
        ui.add_space(4.0);
        if ui
            .add(self.neon_button("Abrir página da release", false, false))
            .clicked()
        {
            let _ = open::that(&rel.url);
        }
    }
}

// ------------------------------------------------------------------ NEON VISUALS
fn aplicar_visuals(ctx: &egui::Context, tema: &Tema) {
    let mut v = egui::Visuals::dark();
    
    v.panel_fill = tema.bg_base;
    v.window_fill = tema.bg_elevated;
    v.extreme_bg_color = tema.bg_deep;
    
    v.widgets.noninteractive.bg_fill = tema.bg_elevated;
    v.widgets.noninteractive.fg_stroke.color = tema.text_primary;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(10);
    
    v.widgets.inactive.bg_fill = tema.bg_elevated;
    v.widgets.inactive.fg_stroke.color = tema.text_primary;
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
    v.widgets.inactive.expansion = 0.0;
    
    v.widgets.hovered.bg_fill = tema.bg_glass;
    v.widgets.hovered.fg_stroke.color = tema.neon_cyan;
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
    v.widgets.hovered.expansion = 1.0;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tema.neon_cyan.gamma_multiply(0.5));
    
    v.widgets.active.bg_fill = tema.neon_cyan.gamma_multiply(0.2);
    v.widgets.active.fg_stroke.color = tema.bg_deep;
    v.widgets.active.corner_radius = egui::CornerRadius::same(10);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, tema.neon_cyan);
    
    // Seleção bem visível (o destaque padrão era quase invisível no tema escuro).
    v.selection.bg_fill = tema.neon_cyan.gamma_multiply(0.38);
    v.selection.stroke.color = egui::Color32::WHITE;
    v.selection.stroke.width = 1.0;
    
    v.window_shadow = egui::epaint::Shadow {
        color: tema.neon_cyan.gamma_multiply(0.1),
        offset: [0, 4],
        blur: 32,
        spread: 0,
    };
    v.popup_shadow = v.window_shadow;
    
    ctx.set_visuals(v);
    
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles = [
        (egui::TextStyle::Heading, fonte_display(30.0)),
        (egui::TextStyle::Body, egui::FontId::new(14.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Monospace, fonte_mono(12.5)),
        (egui::TextStyle::Button, fonte_mono(11.0)),
        (egui::TextStyle::Small, fonte_mono(10.0)),
    ].into();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 10.0);
    style.spacing.combo_width = 180.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

// ------------------------------------------------------------------ NEON BACKGROUND RENDERING
impl MiaApp {
    fn draw_neon_background(&mut self, ctx: &egui::Context, rect: egui::Rect, dt: f32) {
        if self.tema.animate_bg {
            self.bg_time += dt as f64;
            self.bg_grid_offset += dt * 6.0;
            if self.bg_grid_offset > 90.0 {
                self.bg_grid_offset = 0.0;
            }
        }

        let t = self.bg_time as f32;
        let intensity = self.tema.neon_intensity.clamp(0.0, 1.0);
        let accent = self.tema.neon_cyan;
        let gold = self.tema.neon_magenta;
        let cream = self.tema.text_primary;

        let painter = ctx.layer_painter(egui::LayerId::background());

        // 1. Base: gradiente quente (tinta preta sobre papel velho)
        let base_topo = self.tema.bg_deep;
        let base_baixo = self.tema.bg_base.lerp_to_gamma(accent, 0.02);
        gradiente_vertical(&painter, rect, base_topo, base_baixo);

        // 2. Grade de impressão (desliza muito devagar)
        let spacing = 90.0;
        let grid_color = cream.gamma_multiply(0.012 + 0.010 * intensity);
        let off = self.bg_grid_offset;
        let w = rect.width();
        let h = rect.height();

        for i in 0..=(w / spacing) as i32 + 1 {
            let x = rect.left() + i as f32 * spacing - off;
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.0, grid_color),
            );
        }
        for j in 0..=(h / spacing) as i32 + 1 {
            let y = rect.top() + j as f32 * spacing - off;
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                egui::Stroke::new(1.0, grid_color),
            );
        }

        // 3. Composição construtivista (geometria de cartaz)
        // Arco vermelho no canto superior direito.
        let arco = egui::pos2(rect.right() - rect.width() * 0.02, rect.top() - h * 0.06);
        let raio = h * 0.55;
        painter.circle_filled(arco, raio, accent.gamma_multiply(0.020));
        painter.circle_stroke(arco, raio, egui::Stroke::new(1.5, accent.gamma_multiply(0.11)));
        painter.circle_stroke(arco, raio * 0.72, egui::Stroke::new(1.0, cream.gamma_multiply(0.05)));

        // Cunha diagonal (respira lentamente).
        let osc = if self.tema.animate_bg {
            (t * 0.25).sin() * 8.0
        } else {
            0.0
        };
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(rect.right(), rect.top()),
                egui::pos2(rect.right(), rect.top() + h * 0.26 + osc),
                egui::pos2(rect.right() - rect.width() * 0.16, rect.top()),
            ],
            accent.gamma_multiply(0.065),
            egui::Stroke::NONE,
        ));

        // Barras verticais no canto inferior esquerdo.
        let bw = 14.0;
        let bx = rect.left() + 18.0;
        for (i, frac) in [0.12f32, 0.20, 0.07].iter().enumerate() {
            let bh = h * frac;
            let bar = egui::Rect::from_min_size(
                egui::pos2(bx + i as f32 * (bw + 8.0), rect.bottom() - bh),
                egui::vec2(bw, bh),
            );
            painter.rect_filled(
                bar,
                1.0,
                if i == 1 {
                    accent.gamma_multiply(0.10)
                } else {
                    cream.gamma_multiply(0.045)
                },
            );
        }

        // Círculo creme vazado no canto inferior direito.
        let canto = egui::pos2(rect.right() - rect.width() * 0.05, rect.bottom() + h * 0.10);
        painter.circle_stroke(canto, h * 0.30, egui::Stroke::new(1.0, cream.gamma_multiply(0.05)));

        // 3b. Plano diagonal creme atravessando o canto inferior direito.
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(rect.right(), rect.top() + h * 0.56),
                egui::pos2(rect.right(), rect.top() + h * 0.74),
                egui::pos2(rect.left() + w * 0.36, rect.bottom()),
                egui::pos2(rect.left() + w * 0.18, rect.bottom()),
            ],
            cream.gamma_multiply(0.016 + 0.008 * intensity),
            egui::Stroke::NONE,
        ));

        // Filetes diagonais dourados (linhas de construção do cartaz).
        let dither = cream.gamma_multiply(0.035);
        painter.line_segment(
            [
                egui::pos2(rect.left() + w * 0.08, rect.bottom()),
                egui::pos2(rect.left() + w * 0.62, rect.top()),
            ],
            egui::Stroke::new(1.0, dither),
        );
        painter.line_segment(
            [
                egui::pos2(rect.left() + w * 0.10, rect.bottom()),
                egui::pos2(rect.left() + w * 0.64, rect.top()),
            ],
            egui::Stroke::new(1.0, gold.gamma_multiply(0.028)),
        );

        // 3c. Trama de meio-tom (halftone) no canto superior esquerdo.
        let passo = 15.0;
        let hx0 = rect.left() + 22.0;
        let hy0 = rect.top() + 24.0;
        for gy in 0..9 {
            for gx in 0..11 {
                let dist = ((gx as f32 - 2.0).powi(2) + (gy as f32 - 1.0).powi(2)).sqrt();
                let raio = (1.0 - (dist / 11.0)).max(0.0) * 2.1;
                if raio > 0.35 {
                    painter.circle_filled(
                        egui::pos2(hx0 + gx as f32 * passo, hy0 + gy as f32 * passo),
                        raio,
                        accent.gamma_multiply(0.10 + 0.08 * intensity),
                    );
                }
            }
        }

        // 3d. Tipografia fantasma (MIA gigante no rodapé direito).
        let ghost = cream.gamma_multiply(0.022 + 0.010 * intensity);
        let tam_ghost = (h * 0.58).clamp(180.0, 520.0);
        painter.text(
            egui::pos2(rect.right() - 12.0, rect.bottom() + 8.0),
            egui::Align2::RIGHT_BOTTOM,
            "MIA",
            fonte_display(tam_ghost),
            ghost,
        );

        // 4. Faixas de luz lentas (poeira em suspensão)
        for line in &mut self.bg_lines {
            if self.tema.animate_bg {
                line.x += line.angle.cos() * line.speed * dt * 18.0;
                line.y += line.angle.sin() * line.speed * dt * 18.0;

                if line.x < rect.left() - 220.0 { line.x = rect.right() + 220.0; }
                if line.x > rect.right() + 220.0 { line.x = rect.left() - 220.0; }
                if line.y < rect.top() - 220.0 { line.y = rect.bottom() + 220.0; }
                if line.y > rect.bottom() + 220.0 { line.y = rect.top() - 220.0; }
            }

            let end_x = line.x + line.angle.cos() * line.length;
            let end_y = line.y + line.angle.sin() * line.length;
            let pulse = (t * 1.3 + line.x * 0.01).sin() * 0.5 + 0.5;
            let alpha = (line.alpha * (0.55 + 0.45 * pulse) * intensity * 0.8).clamp(0.0, 1.0);

            painter.line_segment(
                [egui::pos2(line.x, line.y), egui::pos2(end_x, end_y)],
                egui::Stroke::new(2.0, line.color.gamma_multiply(alpha)),
            );
            painter.line_segment(
                [egui::pos2(line.x, line.y), egui::pos2(end_x, end_y)],
                egui::Stroke::new(7.0, line.color.gamma_multiply(alpha * 0.25)),
            );
        }

        // 5. Feixe de luz diagonal atravessando a tela.
        if self.tema.animate_bg {
            let fase = ((t * 0.022) % 1.7) - 0.35;
            let feixe_x = rect.left() + fase * rect.width();
            let brilho = 0.030 + 0.012 * ((t * 0.4).sin() * 0.5 + 0.5);
            feixe_diagonal(
                &painter,
                rect,
                feixe_x,
                rect.width() * 0.14,
                cream.gamma_multiply(brilho * intensity.max(0.2)),
                0.35,
            );

            let fase2 = (((t * 0.013) + 0.55) % 1.9) - 0.45;
            feixe_diagonal(
                &painter,
                rect,
                rect.left() + fase2 * rect.width(),
                rect.width() * 0.08,
                gold.gamma_multiply(0.018 * intensity.max(0.2)),
                -0.28,
            );
        }

        // 6. Pulso central muito discreto (calor da lâmpada).
        let pulso = (t * 0.7).sin() * 0.5 + 0.5;
        painter.circle_filled(
            rect.center(),
            240.0 + 30.0 * pulso,
            accent.gamma_multiply(0.004 + 0.003 * pulso),
        );

        if self.tema.animate_bg {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

// ------------------------------------------------------------------ ATMOSFERA / HELPERS DE PINTURA

fn gradiente_vertical(
    painter: &egui::Painter,
    rect: egui::Rect,
    topo: egui::Color32,
    baixo: egui::Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), topo);
    mesh.colored_vertex(rect.right_top(), topo);
    mesh.colored_vertex(rect.right_bottom(), baixo);
    mesh.colored_vertex(rect.left_bottom(), baixo);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Quadrilátero com uma cor por canto (gradiente em qualquer direção).
fn gradiente_quad(
    painter: &egui::Painter,
    rect: egui::Rect,
    tl: egui::Color32,
    tr: egui::Color32,
    br: egui::Color32,
    bl: egui::Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Feixe de luz inclinado, com as bordas suaves.
fn feixe_diagonal(
    painter: &egui::Painter,
    rect: egui::Rect,
    x: f32,
    largura: f32,
    cor: egui::Color32,
    inclinacao: f32,
) {
    let dy = rect.height() * inclinacao;
    let x0 = x;
    let x1 = x + largura * 0.42;
    let x2 = x + largura;
    let vazio = egui::Color32::TRANSPARENT;

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(egui::pos2(x0, rect.top()), vazio);
    mesh.colored_vertex(egui::pos2(x1, rect.top()), cor);
    mesh.colored_vertex(egui::pos2(x2, rect.top()), vazio);
    mesh.colored_vertex(egui::pos2(x0 + dy, rect.bottom()), vazio);
    mesh.colored_vertex(egui::pos2(x1 + dy, rect.bottom()), cor);
    mesh.colored_vertex(egui::pos2(x2 + dy, rect.bottom()), vazio);
    // metade esquerda
    mesh.add_triangle(0, 1, 4);
    mesh.add_triangle(0, 4, 3);
    // metade direita
    mesh.add_triangle(1, 2, 5);
    mesh.add_triangle(1, 5, 4);
    painter.add(egui::Shape::mesh(mesh));
}

/// Vinheta de filme: escurece as quatro bordas da tela.
fn vinheta(painter: &egui::Painter, rect: egui::Rect, forca: u8) {
    let preto = egui::Color32::from_black_alpha(forca);
    let vazio = egui::Color32::TRANSPARENT;
    let h = (rect.height() * 0.22).min(230.0);
    let w = (rect.width() * 0.10).min(250.0);

    gradiente_quad(
        painter,
        egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), rect.top() + h)),
        preto, preto, vazio, vazio,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - h), rect.right_bottom()),
        vazio, vazio, preto, preto,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + w, rect.bottom())),
        preto, vazio, vazio, preto,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(egui::pos2(rect.right() - w, rect.top()), rect.right_bottom()),
        vazio, preto, preto, vazio,
    );
}

/// Marca "MIA" em bloco vermelho recortado, estilo cartaz construtivista.
fn pintar_marca(ui: &mut egui::Ui, tema: &Tema, w: f32, h: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    // Sombra dura deslocada (impressão em offset).
    ui.painter().rect_filled(
        egui::Rect::from_min_size(
            rect.left_top() + egui::vec2(h * 0.10, h * 0.12),
            rect.size(),
        ),
        egui::CornerRadius::same(2),
        tema.neon_magenta.gamma_multiply(0.55),
    );

    let p = ui.painter();
    let corte = h * 0.26;

    // Halo quente atrás do bloco.
    p.rect_filled(
        rect.expand(3.0),
        egui::CornerRadius::same(3),
        tema.neon_cyan.gamma_multiply(0.14),
    );

    // Bloco com o canto inferior direito recortado.
    p.add(egui::Shape::convex_polygon(
        vec![
            rect.left_top(),
            rect.right_top(),
            egui::pos2(rect.right(), rect.bottom() - corte),
            egui::pos2(rect.right() - corte, rect.bottom()),
            rect.left_bottom(),
        ],
        tema.neon_cyan,
        egui::Stroke::NONE,
    ));

    // Faixa escura sutil na base do bloco (dá peso de cartaz).
    p.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(rect.left(), rect.bottom() - h * 0.18),
            egui::pos2(rect.right() - corte, rect.bottom() - h * 0.18),
            egui::pos2(rect.right() - corte, rect.bottom()),
            rect.left_bottom(),
        ],
        egui::Color32::from_black_alpha(34),
        egui::Stroke::NONE,
    ));

    // Fio creme no topo (impressão) e marca dourada.
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
            egui::vec2(rect.width() - 12.0, 1.5),
        ),
        0.0,
        tema.creme.gamma_multiply(0.75),
    );
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.right() - 10.0, rect.top() + 3.0),
            egui::vec2(6.0, 3.0),
        ),
        0.0,
        tema.neon_magenta,
    );

    p.text(
        egui::pos2(rect.center().x, rect.center().y + h * 0.04),
        egui::Align2::CENTER_CENTER,
        "MIA",
        fonte_display(h * 1.16),
        tema.creme,
    );

    resp
}


/// Detalhes sobre a capa: moldura, cantoneiras, brilho e véu com autor/ano.
fn pintar_capa_detalhes(
    ui: &egui::Ui,
    rect: egui::Rect,
    h: f32,
    t: f32,
    tema: &Tema,
    autor: &str,
    ano: &str,
) {
    let p = ui.painter().with_clip_rect(rect);

    // Moldura interna fina (o "passe-partout" do cartaz).
    p.rect_stroke(
        rect.shrink(0.5),
        1.0,
        egui::Stroke::new(1.0, tema.text_primary.gamma_multiply(0.05 + 0.12 * h)),
        egui::StrokeKind::Inside,
    );

    // Cantoneiras de registro (douradas no hover).
    let len = 10.0 + 2.0 * h;
    let cor = tema.text_primary
        .lerp_to_gamma(tema.neon_magenta, h * 0.9)
        .gamma_multiply(0.14 + 0.62 * h);
    let st = egui::Stroke::new(1.0 + 0.4 * h, cor);
    let r = rect.shrink(5.0);
    p.line_segment([r.left_top(), egui::pos2(r.left() + len, r.top())], st);
    p.line_segment([r.left_top(), egui::pos2(r.left(), r.top() + len)], st);
    p.line_segment([r.right_bottom(), egui::pos2(r.right() - len, r.bottom())], st);
    p.line_segment([r.right_bottom(), egui::pos2(r.right(), r.bottom() - len)], st);
    p.line_segment([r.right_top(), egui::pos2(r.right() - len, r.top())], st);
    p.line_segment([r.right_top(), egui::pos2(r.right(), r.top() + len)], st);
    p.line_segment([r.left_bottom(), egui::pos2(r.left() + len, r.bottom())], st);
    p.line_segment([r.left_bottom(), egui::pos2(r.left(), r.bottom() - len)], st);

    if h <= 0.01 {
        return;
    }

    // Spotlight suave sob o cursor (luz de leitura).
    if let Some(ptr) = ui.ctx().pointer_hover_pos() {
        if rect.contains(ptr) {
            let raio = rect.width() * 0.62;
            for (i, f) in [1.0f32, 0.66, 0.36].iter().enumerate() {
                p.circle_filled(
                    ptr,
                    raio * f,
                    tema.neon_magenta.gamma_multiply(h * (0.045 + i as f32 * 0.03)),
                );
            }
        }
    }

    // Moldura dourada interna que acende no hover.
    p.rect_stroke(
        rect.shrink(2.0),
        1.0,
        egui::Stroke::new(1.0 + 0.6 * h, tema.neon_magenta.gamma_multiply(0.55 * h)),
        egui::StrokeKind::Inside,
    );

    // Brilho diagonal correndo pela capa.
    let ciclo = (t * 0.5) % 1.0;
    let x = rect.left() - rect.width() * 0.7 + ciclo * rect.width() * 2.4;
    feixe_diagonal(
        &p,
        rect,
        x,
        rect.width() * (0.34 + 0.12 * h),
        tema.text_primary.gamma_multiply((0.16 + 0.22 * h) * h.max(0.25)),
        0.22,
    );

    // Véu inferior com autor e ano.
    let alto = rect.height() * 0.34;
    let preto = egui::Color32::from_black_alpha((150.0 * h) as u8);
    gradiente_quad(
        &p,
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - alto),
            rect.right_bottom(),
        ),
        egui::Color32::TRANSPARENT,
        egui::Color32::TRANSPARENT,
        preto,
        preto,
    );

    let autor_curto = if autor.chars().count() > 26 {
        format!("{}…", autor.chars().take(25).collect::<String>())
    } else {
        autor.to_string()
    };
    p.text(
        egui::pos2(rect.left() + 9.0, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        autor_curto,
        fonte_mono(8.5),
        tema.creme.gamma_multiply(h),
    );
    p.text(
        egui::pos2(rect.right() - 9.0, rect.bottom() - 8.0),
        egui::Align2::RIGHT_BOTTOM,
        ano,
        fonte_mono(8.5),
        tema.neon_magenta.gamma_multiply(0.95 * h),
    );
}

/// Emblema geométrico do estado vazio.
fn pintar_emblema(painter: &egui::Painter, rect: egui::Rect, tema: &Tema) {
    let c = rect.center();
    let r = rect.height() * 0.38;

    painter.circle_filled(c, r * 0.62, tema.neon_cyan.gamma_multiply(0.10));
    painter.circle_stroke(c, r, egui::Stroke::new(1.5, tema.neon_cyan.gamma_multiply(0.65)));

    for i in 0..3 {
        let off = (i as f32 - 1.0) * 12.0;
        painter.line_segment(
            [
                egui::pos2(c.x - 34.0 + off, c.y + 26.0),
                egui::pos2(c.x + 34.0 + off, c.y - 26.0),
            ],
            egui::Stroke::new(3.0, tema.text_primary.gamma_multiply(0.16)),
        );
    }

    // Losango vermelho no topo do emblema.
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x, c.y - r - 12.0),
            egui::pos2(c.x + 7.0, c.y - r),
            egui::pos2(c.x, c.y - r + 12.0),
            egui::pos2(c.x - 7.0, c.y - r),
        ],
        tema.neon_cyan,
        egui::Stroke::NONE,
    ));
}

// ------------------------------------------------------------------ ÍCONES VETORIAIS

#[derive(Clone, Copy)]
enum Icone {
    Catalogo,
    Downloads,
    Sincronizar,
    Indexar,
    Kindle,
    Config,
}

/// Ícones desenhados em linha: ficam nítidos e monocromáticos no tema.
fn pintar_icone(painter: &egui::Painter, rect: egui::Rect, icone: Icone, cor: egui::Color32) {
    let st = egui::Stroke::new(1.4, cor);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();

    match icone {
        Icone::Catalogo => {
            for i in 0..3 {
                let y = rect.top() + h * (0.26 + i as f32 * 0.24);
                painter.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    st,
                );
                painter.circle_filled(egui::pos2(rect.left() + 0.5, y), 1.3, cor);
            }
        }
        Icone::Downloads => {
            let cx = c.x;
            painter.line_segment(
                [egui::pos2(cx, rect.top()), egui::pos2(cx, rect.top() + h * 0.52)],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(cx - w * 0.20, rect.top() + h * 0.34),
                    egui::pos2(cx, rect.top() + h * 0.56),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(cx + w * 0.20, rect.top() + h * 0.34),
                    egui::pos2(cx, rect.top() + h * 0.56),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left(), rect.top() + h * 0.70),
                    egui::pos2(rect.left(), rect.bottom()),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left(), rect.bottom()),
                    egui::pos2(rect.right(), rect.bottom()),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.right(), rect.top() + h * 0.70),
                    egui::pos2(rect.right(), rect.bottom()),
                ],
                st,
            );
        }
        Icone::Sincronizar => {
            let r = w * 0.34;
            painter.circle_stroke(c, r, st);
            let ang = -0.9f32;
            let px = c.x + r * ang.cos();
            let py = c.y + r * ang.sin();
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(px, py - 4.0),
                    egui::pos2(px + 5.0, py),
                    egui::pos2(px, py + 4.0),
                ],
                cor,
                egui::Stroke::NONE,
            ));
        }
        Icone::Indexar => {
            for i in 0..3 {
                let y = rect.top() + h * (0.24 + i as f32 * 0.27);
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), y),
                        egui::pos2(rect.left() + w * 0.62, y),
                    ],
                    st,
                );
            }
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(rect.right(), c.y),
                    egui::pos2(rect.right() - w * 0.16, c.y - h * 0.15),
                    egui::pos2(rect.right() - w * 0.32, c.y),
                    egui::pos2(rect.right() - w * 0.16, c.y + h * 0.15),
                ],
                cor,
                egui::Stroke::NONE,
            ));
        }
        Icone::Kindle => {
            let r = rect.shrink(w * 0.04);
            painter.rect_stroke(r, 2.0, st, egui::StrokeKind::Inside);
            painter.line_segment(
                [r.left_top(), egui::pos2(r.center().x, r.center().y + h * 0.08)],
                st,
            );
            painter.line_segment(
                [r.right_top(), egui::pos2(r.center().x, r.center().y + h * 0.08)],
                st,
            );
        }
        Icone::Config => {
            painter.circle_stroke(c, w * 0.20, st);
            painter.circle_filled(c, w * 0.065, cor);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                painter.line_segment(
                    [
                        egui::pos2(c.x + w * 0.28 * a.cos(), c.y + w * 0.28 * a.sin()),
                        egui::pos2(c.x + w * 0.40 * a.cos(), c.y + w * 0.40 * a.sin()),
                    ],
                    st,
                );
            }
        }
    }
}

fn linha_nav(
    ui: &mut egui::Ui,
    icone: Icone,
    titulo: &str,
    ativo: bool,
    tema: &Tema,
    compacto: bool,
) -> egui::Response {
    let largura = ui.available_width();
    let altura = 40.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(largura, altura), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let corte = if compacto { 6.0 } else { 10.0 };

    if ativo {
        // Bloco vermelho com canto inferior direito chanfrado (assinatura construtivista).
        p.add(egui::Shape::convex_polygon(
            vec![
                rect.left_top(),
                rect.right_top(),
                rect.right_bottom() - egui::vec2(0.0, corte),
                egui::pos2(rect.right() - corte, rect.bottom()),
                rect.left_bottom(),
            ],
            tema.neon_cyan,
            egui::Stroke::NONE,
        ));
        // Fio dourado de topo.
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 3.0, rect.top() + 2.0),
                egui::vec2(rect.width() - 10.0, 1.5),
            ),
            0.0,
            tema.neon_magenta.gamma_multiply(0.85),
        );
        // Marcador creme à esquerda.
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 9.0),
                egui::vec2(3.0, altura - 18.0),
            ),
            1.0,
            tema.creme,
        );
    } else if resp.hovered() {
        p.rect_filled(
            rect,
            egui::CornerRadius::same(4),
            tema.bg_glass.gamma_multiply(0.65),
        );
        p.rect_stroke(
            rect,
            egui::CornerRadius::same(4),
            egui::Stroke::new(1.0, tema.neon_magenta.gamma_multiply(0.35)),
            egui::StrokeKind::Inside,
        );
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 9.0),
                egui::vec2(2.0, altura - 18.0),
            ),
            1.0,
            tema.neon_magenta.gamma_multiply(0.8),
        );
    }

    let cor = if ativo { tema.creme } else if resp.hovered() { tema.text_primary } else { tema.text_secondary };
    let centro_icone = if compacto {
        rect.center().x
    } else {
        rect.left() + 22.0
    };
    let ir = egui::Rect::from_center_size(
        egui::pos2(centro_icone, rect.center().y),
        egui::vec2(16.0, 16.0),
    );
    pintar_icone(p, ir, icone, cor);
    if !compacto {
        p.text(
            egui::pos2(rect.left() + 42.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            titulo,
            fonte_mono(11.0),
            cor,
        );
        if ativo {
            p.text(
                egui::pos2(rect.right() - 12.0, rect.center().y),
                egui::Align2::RIGHT_CENTER,
                "›",
                fonte_mono(14.0),
                tema.neon_magenta,
            );
        }
    }

    resp
}

fn linha_acao(
    ui: &mut egui::Ui,
    icone: Icone,
    titulo: &str,
    tema: &Tema,
    compacto: bool,
) -> egui::Response {
    let largura = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(largura, 34.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();

    p.rect_filled(
        rect,
        egui::CornerRadius::same(4),
        if resp.hovered() {
            tema.bg_glass.gamma_multiply(0.7)
        } else {
            egui::Color32::from_black_alpha(40)
        },
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(4),
        egui::Stroke::new(
            1.0,
            if resp.hovered() {
                tema.neon_magenta.gamma_multiply(0.55)
            } else {
                tema.text_primary.gamma_multiply(0.09)
            },
        ),
        egui::StrokeKind::Inside,
    );
    if resp.hovered() {
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 7.0),
                egui::vec2(2.0, rect.height() - 14.0),
            ),
            1.0,
            tema.neon_magenta,
        );
    }

    let centro_icone = if compacto {
        rect.center().x
    } else {
        rect.left() + 20.0
    };
    let ir = egui::Rect::from_center_size(
        egui::pos2(centro_icone, rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    let cor_icone = if resp.hovered() { tema.neon_magenta } else { tema.text_secondary };
    pintar_icone(p, ir, icone, cor_icone);
    if !compacto {
        p.text(
            egui::pos2(rect.left() + 38.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            titulo,
            fonte_mono(10.5),
            if resp.hovered() { tema.text_primary } else { tema.text_secondary },
        );
    }

    if compacto {
        resp.on_hover_text(titulo.to_string())
    } else {
        resp
    }
}

/// Chip de filtro ativo (retângulo chanfrado com × clicável).
fn chip_remover(ui: &mut egui::Ui, rotulo: &str, tema: &Tema) -> bool {
    let fonte = fonte_mono(9.0);
    let galeria = ui.painter().layout_no_wrap(rotulo.to_string(), fonte.clone(), tema.creme);
    let w = galeria.size().x + 30.0;
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 24.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let corte = 5.0;
    p.add(egui::Shape::convex_polygon(
        vec![
            rect.left_top(),
            rect.right_top(),
            egui::pos2(rect.right(), rect.bottom() - corte),
            egui::pos2(rect.right() - corte, rect.bottom()),
            rect.left_bottom(),
        ],
        if resp.hovered() {
            tema.neon_cyan.gamma_multiply(0.85)
        } else {
            tema.neon_cyan.gamma_multiply(0.55)
        },
        egui::Stroke::NONE,
    ));
    p.rect_filled(
        egui::Rect::from_min_size(egui::pos2(rect.left(), rect.top()), egui::vec2(rect.width(), 1.5)),
        0.0,
        tema.neon_magenta.gamma_multiply(0.9),
    );
    p.galley(egui::pos2(rect.left() + 9.0, rect.center().y - 6.0), galeria, tema.creme);
    p.text(
        egui::pos2(rect.right() - 9.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        "×",
        fonte_mono(11.0),
        tema.creme.gamma_multiply(0.85),
    );
    resp.clicked()
}

// ------------------------------------------------------------------ UI COMPONENTS
impl MiaApp {
    /// Botão de dobrar/desdobrar a barra lateral.
    fn botao_lateral(&self, ui: &mut egui::Ui, glifo: &str) -> egui::Response {
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(24.0, 22.0), egui::Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        p.rect_filled(
            rect,
            3.0,
            if resp.hovered() { self.tema.neon_cyan } else { self.tema.bg_elevated },
        );
        p.rect_stroke(
            rect,
            3.0,
            egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.15)),
            egui::StrokeKind::Inside,
        );
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            glifo,
            fonte_mono(11.0),
            if resp.hovered() { self.tema.creme } else { self.tema.text_secondary },
        );
        resp
    }

    /// Vinheta pintada por cima de tudo (profundidade de filme).
    fn overlay_atmosfera(&self, ctx: &egui::Context) {
        let rect = ctx.viewport_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("mia_atmosfera"),
        ));

        vinheta(&painter, rect, 46);
    }

    fn neon_card_frame(&self, hover: f32, selected: bool) -> egui::Frame {
        let h = hover.clamp(0.0, 1.0);
        let mut frame = egui::Frame::NONE
            .fill(self.tema.bg_elevated.lerp_to_gamma(self.tema.bg_glass, 0.55 * h))
            .corner_radius(egui::CornerRadius::same(10))
            // Padding interno real: a capa fica dentro da moldura (não cobre
            // os cantos arredondados nem vaza para fora do contorno).
            .inner_margin(egui::Margin::same(6))
            .shadow(egui::epaint::Shadow {
                color: self
                    .tema
                    .neon_cyan
                    .lerp_to_gamma(self.tema.neon_magenta, h * 0.55)
                    .gamma_multiply(0.05 + 0.20 * h),
                offset: [0, (3.0 + 8.0 * h) as i8],
                blur: (12.0 + 22.0 * h) as u8,
                spread: 0,
            });

        if h > 0.01 {
            frame = frame.stroke(egui::Stroke::new(
                1.0 + 0.8 * h,
                self.tema
                    .text_primary
                    .lerp_to_gamma(self.tema.neon_magenta, h * 0.75)
                    .gamma_multiply(0.10 + 0.55 * h),
            ));
        } else if selected {
            frame = frame.stroke(egui::Stroke::new(
                1.0,
                self.tema.neon_magenta.gamma_multiply(0.6),
            ));
        } else {
            frame = frame.stroke(egui::Stroke::new(
                1.0,
                self.tema.text_primary.gamma_multiply(0.07),
            ));
        }
        frame
    }
    
    fn neon_button(&self, text: &str, primary: bool, small: bool) -> egui::Button<'_> {
        let btn = egui::Button::new(
            egui::RichText::new(text.to_uppercase())
                .font(fonte_mono(if small { 9.5 } else { 10.5 }))
                .strong()
                .color(if primary { self.tema.creme } else { self.tema.text_primary })
        )
        .corner_radius(egui::CornerRadius::same(4))
        .min_size(egui::vec2(if small { 78.0 } else { 100.0 }, if small { 30.0 } else { 36.0 }));
        
        if primary {
            btn.fill(self.tema.neon_cyan)
                .stroke(egui::Stroke::new(1.0, self.tema.creme.gamma_multiply(0.35)))
        } else {
            btn.fill(egui::Color32::from_black_alpha(60))
                .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.22)))
        }
    }
    
    /// Cabeçalho de modal em estilo cartaz: bloco vermelho chanfrado, título
    /// em display, subtítulo monoespaçado e filete dourado. Retorna `true` se
    /// o botão de fechar foi clicado.
    fn cabecalho_modal(&self, ui: &mut egui::Ui, titulo: &str, subtitulo: &str) -> bool {
        let largura = ui.available_width().max(240.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(largura, 44.0), egui::Sense::hover());
        let x_rect = egui::Rect::from_center_size(
            egui::pos2(rect.right() - 14.0, rect.center().y),
            egui::vec2(22.0, 22.0),
        );
        let resp_x = ui
            .interact(x_rect, ui.make_persistent_id(("fechar_modal", titulo)), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        p.rect_filled(rect, 0.0, self.tema.bg_deep);
        // Cunha vermelha chanfrada à esquerda.
        p.add(egui::Shape::convex_polygon(
            vec![
                rect.left_top(),
                egui::pos2(rect.left() + 18.0, rect.top()),
                egui::pos2(rect.left() + 8.0, rect.bottom()),
                rect.left_bottom(),
            ],
            self.tema.neon_cyan,
            egui::Stroke::NONE,
        ));
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - 2.0),
                egui::vec2(rect.width(), 2.0),
            ),
            0.0,
            self.tema.neon_magenta,
        );
        p.text(
            egui::pos2(rect.left() + 24.0, rect.top() + 6.0),
            egui::Align2::LEFT_TOP,
            titulo,
            fonte_display(22.0),
            self.tema.creme,
        );
        p.text(
            egui::pos2(rect.left() + 25.0, rect.bottom() - 12.0),
            egui::Align2::LEFT_BOTTOM,
            subtitulo,
            fonte_mono(7.0),
            self.tema.neon_magenta,
        );
        if resp_x.hovered() {
            p.rect_filled(x_rect, 2.0, self.tema.neon_cyan);
        }
        p.text(
            x_rect.center(),
            egui::Align2::CENTER_CENTER,
            "×",
            fonte_mono(13.0),
            if resp_x.hovered() { self.tema.creme } else { self.tema.text_secondary },
        );
        // Estrela dourada no canto direito.
        p.text(
            egui::pos2(rect.right() - 32.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            "★",
            fonte_mono(11.0),
            self.tema.neon_magenta,
        );
        ui.add_space(10.0);
        resp_x.clicked()
    }

    fn card_ui(&mut self, ui: &mut egui::Ui, idx: usize, card_w: f32) {
        let obra = match self.obras.get(idx) { Some(o) => o.clone(), None => return };
        self.pedir_capa(&obra);
        let chave = format!("{}|{}|{}", obra.autor, obra.ano, obra.titulo);
        let fmt_atual = obra.fmt.clone().unwrap_or_else(|| self.formato.clone());

        let tem_kindle = self.arquivo_para_kindle(&obra).is_some();
        // Padding interno do card (o mesmo do `neon_card_frame`). A capa é
        // dimensionada dentro dessa área, então nunca cobre a moldura.
        let pad = 6.0;
        let inner_w = (card_w - pad * 2.0).max(1.0);
        let capa_h = inner_w * (covers::CAPA_H as f32 / covers::CAPA_W as f32);
        let bar_h = if tem_kindle { 44.0 } else { 0.0 };
        let card_h = capa_h + bar_h + pad * 2.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
        // Entrada em cascata (stagger): cada card sobe suavemente na página.
        let idx_pagina = idx % POR_PAGINA;
        let atraso = idx_pagina as f32 * 0.028;
        let prog = (((self.tempo_pagina as f32) - atraso) / 0.30).clamp(0.0, 1.0);
        let ease = 1.0 - (1.0 - prog).powi(3);
        let desloc = (1.0 - ease) * 18.0;
        if prog < 1.0 {
            ui.ctx().request_repaint();
        }
        let rect = rect.translate(egui::vec2(0.0, desloc));
        // Hover do card inteiro: o `resp` sozinho só detecta a moldura, porque
        // a capa é um widget filho (Sense::click) e fica por cima no hit-test.
        let hovered = ui.rect_contains_pointer(rect);
        let h = ui.ctx().animate_bool_with_time(resp.id, hovered, 0.16);
        let frame = self.neon_card_frame(h, false);
        let mut card_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        #[derive(Clone)]
        enum AcaoCard {
            Formato(String, bool),
            Converter(String),
            Kindle,
        }
        let mut acao: Option<AcaoCard> = None;

        frame.show(&mut card_ui, |ui| {
            ui.set_min_size(egui::vec2(inner_w, capa_h + bar_h));
            ui.set_max_size(egui::vec2(inner_w, capa_h + bar_h));
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            // ---- CAPA ----
            // A capa ocupa exatamente a área interna do card (já com o padding
            // do frame), ficando totalmente dentro do contorno arredondado.
            let (capa_rect, capa_resp) = ui.allocate_exact_size(
                egui::vec2(inner_w, capa_h),
                egui::Sense::click(),
            );

            if let Some(tex) = self.capas.get(&chave) {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), capa_rect, uv, egui::Color32::WHITE);
            } else {
                // Skeleton construtivista enquanto a capa é gerada.
                let p = ui.painter().with_clip_rect(capa_rect);
                p.rect_filled(capa_rect, 0.0, self.tema.bg_deep);
                let pulso = (self.bg_time as f32 * 2.6).sin() * 0.5 + 0.5;
                p.rect_stroke(
                    capa_rect.shrink(8.0),
                    1.0,
                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.08)),
                    egui::StrokeKind::Inside,
                );
                // Faixa diagonal vermelha no topo.
                p.add(egui::Shape::convex_polygon(
                    vec![
                        capa_rect.left_top(),
                        egui::pos2(capa_rect.right(), capa_rect.top()),
                        egui::pos2(capa_rect.right(), capa_rect.top() + capa_rect.height() * 0.075),
                        egui::pos2(capa_rect.left(), capa_rect.top() + capa_rect.height() * 0.16),
                    ],
                    self.tema.neon_cyan.gamma_multiply(0.22 + 0.10 * pulso),
                    egui::Stroke::NONE,
                ));
                p.text(
                    egui::pos2(capa_rect.center().x, capa_rect.top() + 14.0),
                    egui::Align2::CENTER_TOP,
                    "GERANDO CAPA",
                    fonte_mono(7.5),
                    self.tema.text_muted.gamma_multiply(0.65 + 0.35 * pulso),
                );
                // Barras de título.
                let seed = obra.titulo.bytes().fold(0u32, |a, b| a.wrapping_add(b as u32));
                let largura_max = capa_rect.width() * 0.78;
                let alt_bar = (capa_rect.height() * 0.045).clamp(6.0, 12.0);
                for i in 0..3u32 {
                    let frac = 0.92 - ((seed.wrapping_mul(i + 7) % 34) as f32 / 100.0);
                    let w = largura_max * frac.max(0.46);
                    let y = capa_rect.center().y - 18.0 + i as f32 * (capa_rect.height() * 0.072);
                    let bar = egui::Rect::from_center_size(
                        egui::pos2(capa_rect.center().x, y),
                        egui::vec2(w, alt_bar),
                    );
                    p.rect_filled(bar, 2.0, self.tema.text_primary.gamma_multiply(0.07 + 0.055 * pulso));
                }
                // Varredura de luz.
                let x = capa_rect.left() + pulso * capa_rect.width() * 1.4 - capa_rect.width() * 0.2;
                feixe_diagonal(
                    &p,
                    capa_rect,
                    x,
                    capa_rect.width() * 0.30,
                    self.tema.text_primary.gamma_multiply(0.05 + 0.05 * pulso),
                    0.20,
                );
                // Barras de autor e ano.
                let autor_bar = egui::Rect::from_min_size(
                    egui::pos2(capa_rect.left() + 12.0, capa_rect.bottom() - 20.0),
                    egui::vec2(capa_rect.width() * 0.32, 5.0),
                );
                p.rect_filled(autor_bar, 2.0, self.tema.text_primary.gamma_multiply(0.10));
                let ano_bar = egui::Rect::from_min_size(
                    egui::pos2(capa_rect.right() - 12.0 - capa_rect.width() * 0.16, capa_rect.bottom() - 20.0),
                    egui::vec2(capa_rect.width() * 0.16, 5.0),
                );
                p.rect_filled(ano_bar, 2.0, self.tema.neon_magenta.gamma_multiply(0.22));
                // Emblema pulsante.
                p.circle_stroke(
                    egui::pos2(capa_rect.center().x, capa_rect.bottom() - 58.0),
                    14.0,
                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.35 + 0.25 * pulso)),
                );
            }

            // Moldura de impressão, cantoneiras e brilho de hover sobre a capa.
            pintar_capa_detalhes(
                ui,
                capa_rect,
                h,
                self.bg_time as f32,
                &self.tema,
                &obra.autor,
                &obra.ano,
            );

            // Hover: apenas o cursor indica que a capa é clicável
            if capa_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            // Menu de contexto: baixar/converter em outro formato.
            if obra.caminho_local.is_some() || tem_kindle || !obra.url.is_empty() {
                capa_resp.context_menu(|ui| {
                    ui.label(
                        egui::RichText::new("Baixar ou converter como")
                            .size(11.0)
                            .color(self.tema.text_secondary),
                    );
                    for fmt in crate::converter::FORMATOS {
                        if ui.button(fmt).clicked() {
                            acao = Some(AcaoCard::Converter(fmt.to_string()));
                            ui.close();
                        }
                    }
                });
            }

            // Selo de formato (canto superior direito) — etiqueta chanfrada.
            {
                let p = ui.painter();
                let selo_w = 44.0;
                let selo_h = 19.0;
                let selo = egui::Rect::from_min_size(
                    capa_rect.right_top() + egui::vec2(-selo_w - 8.0, 8.0),
                    egui::vec2(selo_w, selo_h),
                );
                p.add(egui::Shape::convex_polygon(
                    vec![
                        selo.left_top(),
                        selo.right_top(),
                        selo.right_bottom() - egui::vec2(0.0, 5.0),
                        egui::pos2(selo.right() - 5.0, selo.bottom()),
                        selo.left_bottom(),
                    ],
                    egui::Color32::from_rgba_unmultiplied(10, 10, 10, 228),
                    egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.85 + 0.15 * h)),
                ));
                p.rect_filled(
                    egui::Rect::from_min_size(selo.left_top(), egui::vec2(4.0, selo_h)),
                    0.0,
                    self.tema.neon_cyan,
                );
                p.text(
                    egui::pos2(selo.center().x + 2.0, selo.center().y),
                    egui::Align2::CENTER_CENTER,
                    &fmt_atual,
                    fonte_mono(8.5),
                    self.tema.creme,
                );
            }
            // Selo dourado de "no acervo" para obras já baixadas.
            if obra.caminho_local.is_some() {
                let p = ui.painter();
                let c = capa_rect.left_top() + egui::vec2(17.0, 17.0);
                p.circle_filled(c, 8.5, self.tema.neon_magenta);
                p.circle_stroke(c, 10.5, egui::Stroke::new(1.0, self.tema.creme.gamma_multiply(0.55)));
                p.text(c, egui::Align2::CENTER_CENTER, "✓", fonte_mono(9.0), self.tema.bg_deep);
            }

            if capa_resp.clicked() {
                let existe = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, &fmt_atual).exists();
                acao = Some(AcaoCard::Formato(fmt_atual.clone(), existe));
            }

            // ---- BARRA INFERIOR (somente baixados): enviar para o Kindle ----
            if tem_kindle {
                let (bar_rect, _) = ui.allocate_exact_size(
                    egui::vec2(inner_w, bar_h),
                    egui::Sense::hover(),
                );
                let p = ui.painter();
                p.rect_filled(bar_rect, 0.0, self.tema.bg_deep);
                p.hline(
                    bar_rect.left()..=bar_rect.right(),
                    bar_rect.top(),
                    egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.42)),
                );

                let btn_k = bar_rect.shrink2(egui::vec2(6.0, 6.0));
                let resp_k = ui
                    .interact(
                        btn_k,
                        ui.make_persistent_id(("kindle", idx, &chave)),
                        egui::Sense::click(),
                    )
                    .on_hover_text("Enviar para o Kindle");
                if resp_k.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let p = ui.painter();
                let hover = resp_k.hovered();
                let fundo = if hover { self.tema.neon_cyan } else { self.tema.bg_elevated };
                p.rect_filled(btn_k, 3.0, fundo);
                p.rect_stroke(
                    btn_k,
                    3.0,
                    egui::Stroke::new(
                        1.0,
                        if hover {
                            self.tema.creme.gamma_multiply(0.5)
                        } else {
                            self.tema.neon_magenta.gamma_multiply(0.55)
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                // Ícone de leitor Kindle
                let dev = egui::Rect::from_center_size(
                    egui::pos2(btn_k.left() + 16.0, btn_k.center().y),
                    egui::vec2(11.0, 16.0),
                );
                p.rect_filled(dev, 1.5, if hover { self.tema.creme } else { self.tema.neon_magenta });
                p.rect_filled(dev.shrink2(egui::vec2(1.6, 2.6)), 0.5, self.tema.bg_deep);
                // Wordmark
                p.text(
                    egui::pos2(btn_k.left() + 27.0, btn_k.center().y),
                    egui::Align2::LEFT_CENTER,
                    "KINDLE",
                    fonte_display(14.0),
                    self.tema.creme,
                );
                p.text(
                    egui::pos2(btn_k.right() - 7.0, btn_k.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "→",
                    fonte_mono(10.0),
                    if hover { self.tema.creme } else { self.tema.neon_magenta },
                );
                if resp_k.clicked() {
                    acao = Some(AcaoCard::Kindle);
                }
            }
        });

        match acao {
            Some(AcaoCard::Formato(fmt, abrir)) => {
                if abrir {
                    let caminho = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, &fmt);
                    let _ = open::that(caminho);
                } else {
                    self.processar_download(idx, &fmt);
                }
            }
            Some(AcaoCard::Converter(fmt)) => self.converter_card(idx, fmt),
            Some(AcaoCard::Kindle) => self.enviar_kindle(idx),
            None => {}
        }
    }

    fn converter_card(&mut self, idx: usize, fmt: String) {
        let Some(obra) = self.obras.get(idx).cloned() else { return };
        let local = works::ObraLocal {
            autor: obra.autor.clone(),
            titulo: obra.titulo.clone(),
            ano: obra.ano.clone(),
            url: obra.url.clone(),
            arquivo: self.arquivo_para_kindle(&obra),
        };
        let tx = self.tx.clone();
        self.atividade = Some((format!("Baixando “{}” em {fmt}…", obra.titulo), -1.0));
        std::thread::spawn(move || {
            match works::converter_obra_local(&local, &fmt) {
                Ok(_) => { let _ = tx.send(Msg::DownloadOk { fmt }); }
                Err(e) => { let _ = tx.send(Msg::DownloadFalha(e.to_string())); }
            }
        });
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        // Error modal
        if let Some(msg) = self.janela_erro.clone() {
            let mut open = true;
            egui::Window::new(" ")
                .open(&mut open)
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.75)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(12))
                )
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    if self.cabecalho_modal(ui, "ERRO", "OPERAÇÃO INTERROMPIDA") { self.janela_erro = None; }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(&msg).font(fonte_mono(10.5)).color(self.tema.text_primary));
                    ui.add_space(16.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 36.0))
                        ).clicked() {
                            self.janela_erro = None;
                        }
                    });
                });
            if !open { self.janela_erro = None; }
        }

        // Success modal
        if let Some(msg) = self.janela_ok.clone() {
            let mut open = true;
            egui::Window::new(" ")
                .open(&mut open)
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.85)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(12))
                )
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    if self.cabecalho_modal(ui, "CONCLUÍDO", "OPERAÇÃO FINALIZADA") { self.janela_ok = None; }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new(&msg).font(fonte_mono(10.5)).color(self.tema.text_primary));
                    ui.add_space(16.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 36.0))
                        ).clicked() {
                            self.janela_ok = None;
                        }
                    });
                });
            if !open { self.janela_ok = None; }
        }

        // Atualização
        if self.janela_update && self.update_disponivel.is_some() {
            egui::Window::new("Atualização")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.8)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(16))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        if self.cabecalho_modal(ui, "ATUALIZAÇÃO", "NOVA VERSÃO DISPONÍVEL") {
                            self.janela_update = false;
                        }
                        self.ui_atualizacao(ui);
                        ui.add_space(10.0);
                        if ui.add(self.neon_button("Fechar", false, false)).clicked() {
                            self.janela_update = false;
                        }
                    });
                });
        }
        
        // Confirmation modal
        if let Some((texto, acao)) = self.janela_confirmar.take() {
            let mut confirmado = false;
            let mut cancelado = false;
            egui::Window::new("Confirmar")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.8)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(16))
                )
                .show(ctx, |ui| {
                    ui.set_min_width(400.0);
                    if self.cabecalho_modal(ui, "CONFIRMAR", "AÇÃO REQUER CONFIRMAÇÃO") {
                        cancelado = true;
                    }
                    ui.add_space(6.0);
                    ui.label(egui::RichText::new(&texto).font(fonte_mono(10.5)).color(self.tema.text_primary));
                    ui.add_space(16.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add(self.neon_button("Cancelar", false, false)).clicked() {
                            cancelado = true;
                        }
                        ui.add_space(10.0);
                        if ui.add(self.neon_button("Confirmar", true, false)).clicked() {
                            confirmado = true;
                        }
                    });
                });
            if confirmado {
                acao(self);
            } else if !cancelado {
                self.janela_confirmar = Some((texto, acao));
            }
        }
        
        // Kindle config
        if self.janela_kindle {
            egui::Window::new("Kindle")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.8)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(16))
                )
                .show(ctx, |ui| {
                    ui.set_min_width(460.0);
                    ui.vertical(|ui| {
                        if self.cabecalho_modal(ui, "KINDLE", "CONFIGURAÇÃO DE ENVIO") {
                            self.janela_kindle = false;
                        }
                        ui.add_space(4.0);
                        for linha in [
                            "1) Amazon > Conteúdo e dispositivos > Preferências > Documentos pessoais.",
                            "Adicione seu e-mail @kindle.com e autorize seu e-mail de envio.",
                            "2) Use SENHA DE APP (não a senha normal).",
                            "3) USB: app copia direto se Kindle conectado.",
                        ] {
                            ui.label(
                                egui::RichText::new(linha)
                                    .font(fonte_mono(9.0))
                                    .color(self.tema.text_secondary),
                            );
                        }
                        ui.add_space(10.0);
                        match kindle::localizar_kindle_usb() {
                            Some(docs) => {
                                ui.label(
                                    egui::RichText::new(format!("✓ Kindle conectado por USB: {}", docs.display()))
                                        .size(12.0)
                                        .color(self.tema.neon_green),
                                );
                            }
                            None => {
                                ui.label(
                                    egui::RichText::new("Kindle USB não detectado — o envio será por e-mail.")
                                        .size(11.0)
                                        .color(self.tema.text_muted),
                                );
                            }
                        }
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        let campo = |ui: &mut egui::Ui, rotulo: &str, texto: &mut String, senha: bool| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(rotulo.to_uppercase()).font(fonte_mono(7.5)).strong().color(self.tema.text_muted));
                                let fonte = fonte_mono(11.0);
                                let edit = egui::TextEdit::singleline(texto)
                                    .font(fonte)
                                    .desired_width(f32::INFINITY)
                                    .margin(egui::Margin::symmetric(8, 5))
                                    .background_color(self.tema.bg_deep.gamma_multiply(0.8));
                                if senha {
                                    ui.add(edit.password(true));
                                } else {
                                    ui.add(edit);
                                }
                            });
                        };
                        
                        campo(ui, "E-mail @kindle.com", &mut self.k_kindle_email, false);
                        ui.add_space(10.0);
                        campo(ui, "Seu e-mail", &mut self.k_smtp_email, false);
                        ui.add_space(10.0);
                        
                        ui.label(egui::RichText::new("Provedor").size(12.0).color(self.tema.text_secondary));
                        egui::ComboBox::from_id_salt("provedor")
                            .selected_text(&self.k_provedor)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for (nome, srv, porta) in kindle::presets() {
                                    if ui.selectable_label(self.k_provedor == nome, nome).clicked() {
                                        self.k_provedor = nome.to_string();
                                        self.k_servidor = srv.to_string();
                                        self.k_porta = porta;
                                    }
                                }
                            });
                        ui.add_space(10.0);
                        
                        if self.k_provedor == "Outro" {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("SMTP").size(12.0).color(self.tema.text_secondary));
                                ui.add_space(8.0);
                                ui.add(egui::TextEdit::singleline(&mut self.k_servidor).font(egui::FontId::proportional(14.0)).desired_width(180.0));
                                ui.add_space(12.0);
                                ui.label(egui::RichText::new("Porta").size(12.0).color(self.tema.text_secondary));
                                ui.add_space(4.0);
                                ui.add(egui::DragValue::new(&mut self.k_porta).speed(1).range(1..=65535));
                            });
                            ui.add_space(10.0);
                        }
                        
                        campo(ui, "Senha de app", &mut self.k_smtp_senha, true);
                        ui.add_space(10.0);
                        
                        if !credentials::cofre_disponivel() {
                            ui.label(egui::RichText::new("⚠ Cofre indisponível - senha temporária").size(11.0).color(self.tema.warning));
                        }
                        ui.checkbox(&mut self.k_lembrar, "Lembrar senha (cofre do sistema)");
                        
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(self.neon_button("Cancelar", false, false)).clicked() {
                                    self.janela_kindle = false;
                                }
                                ui.add_space(12.0);
                                if ui.add(self.neon_button("Salvar", true, false)).clicked() {
                                    self.salvar_config_kindle();
                                    self.janela_kindle = false;
                                }
                            });
                        });
                    });
                });
        }
        
        // UI Config
        if self.janela_ui {
            egui::Window::new("Configurações")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .vscroll(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(6))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.8)))
                    .shadow(egui::epaint::Shadow {
                        color: egui::Color32::from_black_alpha(150),
                        offset: [8, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(16))
                )
                .show(ctx, |ui| {
                    ui.set_min_width(430.0);
                    ui.vertical(|ui| {
                        if self.cabecalho_modal(ui, "CONFIGURAÇÕES", "APARÊNCIA E PALETA") {
                            self.janela_ui = false;
                        }
                        ui.add_space(4.0);
                        
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_cyan);
                            ui.label(egui::RichText::new("Vermelho UJR (primário)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_magenta);
                            ui.label(egui::RichText::new("Dourado UJR (secundário)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_amber);
                            ui.label(egui::RichText::new("Âmbar (quente)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_green);
                            ui.label(egui::RichText::new("Creme (destaque)").size(12.0).color(self.tema.text_secondary));
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_deep);
                            ui.label("Fundo profundo");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_base);
                            ui.label("Base");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_elevated);
                            ui.label("Superfície elevada");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_glass);
                            ui.label("Vidro");
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        ui.add(egui::Slider::new(&mut self.tema.neon_intensity, 0.0..=1.0).text("Intensidade Neon"));
                        ui.add_space(8.0);
                        ui.add(egui::Slider::new(&mut self.tema.opacity_bg, 0.0..=0.1).text("Opacidade BG Image"));
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.tema.animate_bg, "Animar fundo neon");
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.tema.show_recommendations, "Mostrar recomendações");
                        
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label("Resolução capas:");
                            let rotulos = [
                                "1x — 471×660", "2x — 942×1320", "3x — 1080p ~1413×1980",
                                "4x — ~1884×2640", "5x — ~2355×3300", "6x — 4K ~2826×3960",
                            ];
                            egui::ComboBox::from_id_salt("capa_escala")
                                .selected_text(rotulos[(self.capa_escala.clamp(1, 6) - 1) as usize])
                                .show_ui(ui, |ui| {
                                    for e in 1..=6u32 {
                                        ui.selectable_value(&mut self.capa_escala, e, rotulos[(e - 1) as usize]);
                                    }
                                });
                        });
                        
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.tema.bg_image).hint_text("Caminho imagem de fundo (opcional)").desired_width(300.0).font(egui::FontId::proportional(14.0)));
                            if ui.button("📁").clicked() { }
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("ATUALIZAÇÕES").size(12.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(6.0);
                        self.ui_atualizacao(ui);
                        
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(self.neon_button("Cancelar", false, false)).clicked() {
                                    self.janela_ui = false;
                                }
                                ui.add_space(12.0);
                                if ui.add(self.neon_button("Aplicar", true, false)).clicked() {
                                    self.tema.salvar();
                                    let mut cfg = carregar_ui_config();
                                    cfg.insert("capa_escala".into(), serde_json::json!(self.capa_escala));
                                    cfg.insert("github_repo".into(), serde_json::json!(self.repo_github.trim()));
                                    cfg.insert("update_auto".into(), serde_json::json!(self.update_auto));
                                    salvar_ui_config(&cfg);
                                    aplicar_visuals(ctx, &self.tema);
                                    self.janela_ui = false;
                                }
                            });
                        });
                    });
                });
        }
    }
}

// ------------------------------------------------------------------ MAIN UI
impl eframe::App for MiaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Animation time
        let dt = ctx.input(|i| i.stable_dt);
        self.tempo_pagina += dt as f64;
        self.draw_neon_background(&ctx, ctx.viewport_rect(), dt);

        // Atalho global de busca (Ctrl+K / Cmd+K).
        let atalho_busca = ctx.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::K)
        });
        if atalho_busca && matches!(self.aba, Aba::Catalogo) {
            self.foco_busca = true;
            ctx.request_repaint();
        }
        
        // Drain messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Autores(a) => {
                    self.autores = a;
                    self.autores_carregando = false;
                    self.pedir_obras_catalogo();
                    self.iniciar_indice_auto();
                }
                Msg::Obras(o) => {
                    self.obras = o;
                    self.pagina = 0;
                    self.tempo_pagina = 0.0;
                    self.pedir_capas_pagina();
                }
                Msg::Anos(a) => {
                    self.anos_autor = a;
                    if !self.filtro_ano.is_empty() && self.filtro_ano != "Todos os Anos" && !self.anos_autor.contains(&self.filtro_ano) {
                        self.filtro_ano.clear();
                        self.pedir_obras_catalogo();
                    }
                }
                Msg::DownloadOk { fmt } => {
                    self.atividade = None;
                    self.subtitulo = format!("Download concluído em {fmt}");
                    som::tocar_fim();
                    self.atualizar_view();
                }
                Msg::DownloadFalha(e) => {
                    self.atividade = None;
                    self.janela_erro = Some(e);
                }
                Msg::CapaPronta { chave, img } => {
                    let tex = ctx.load_texture(&chave, img, egui::TextureOptions::LINEAR);
                    self.capas.insert(chave, tex);
                }
                Msg::CapasArteAtualizada(chaves) => {
                    for chave in &chaves {
                        self.capas.remove(chave);
                        self.capas_pedidas.remove(chave);
                    }
                    self.pedir_capas_pagina();
                }
                Msg::SyncProgresso(s) => { self.subtitulo = s; }
                Msg::SyncFim(n, t, falhas) => {
                    self.sync_pendente = None;
                    self.sync_fim_pendente = true;
                    self.stats = (n as i64, t as i64);
                    self.subtitulo = format!("Sincronização: {n}/{t} autores");
                    self.titulos_cache = None;
                    self.atualizar_view();
                    if !falhas.is_empty() {
                        self.janela_erro = Some(format!(
                            "Sincronização concluída, mas {} autor(es) falharam:\n{}",
                            falhas.len(),
                            falhas.join(", ")
                        ));
                    } else {
                        som::tocar_fim();
                    }
                }
                Msg::IndiceProgresso(s) => { self.subtitulo = s; }
                Msg::IndiceFim { obras, feitos, total, falhas, completo } => {
                    self.indice_pendente = None;
                    self.titulos_cache = None;
                    self.subtitulo = format!("Índice rápido: {obras} obra(s) nova(s) · {feitos}/{total} fontes");
                    if completo {
                        let mut cfg = carregar_config();
                        cfg.insert(
                            "indice_rapido_versao".into(),
                            serde_json::json!(env!("CARGO_PKG_VERSION")),
                        );
                        salvar_config(&cfg);
                    }
                    self.atualizar_view();
                    if !falhas.is_empty() {
                        self.janela_erro = Some(format!(
                            "Indexação concluída, mas {} fonte(s) falharam (a sincronização completa ainda pode encontrá-las):\n{}",
                            falhas.len(),
                            falhas.join("\n")
                        ));
                    } else if completo {
                        som::tocar_fim();
                    }
                }
                Msg::Ok(s) => { self.atividade = None; self.janela_ok = Some(s); }
                Msg::Falha(e) => { self.janela_erro = Some(e); }
                Msg::UpdateResultado(r) => {
                    self.verificando_update = false;
                    // Se esta tag já foi aplicada (mesmo que a versão compilada
                    // ainda seja a antiga, como no repositório de testes v9.9.9),
                    // não anuncia de novo a mesma atualização.
                    let cfg = carregar_ui_config();
                    let aplicado = get_bool(&cfg, "update_aplicado", false);
                    let aplicado_tag = get_str(&cfg, "update_aplicado_tag");
                    let ja_aplicada = aplicado
                        && !aplicado_tag.is_empty()
                        && r.tag.eq_ignore_ascii_case(&aplicado_tag);
                    if updater::mais_nova(&r.tag, updater::versao_atual()) && !ja_aplicada {
                        self.subtitulo = format!("Atualização disponível: {}", r.tag);
                        self.update_progresso = None;
                        self.update_baixado = false;
                        self.update_disponivel = Some(r);
                        self.janela_update = true;
                    } else {
                        self.subtitulo = format!("Versão {} (mais recente)", updater::versao_atual());
                        if self.update_check_manual {
                            self.janela_ok = Some(if ja_aplicada {
                                format!("A atualização {} já foi aplicada neste computador.", r.tag)
                            } else {
                                format!(
                                    "Você já está na versão mais recente ({}).",
                                    updater::versao_atual()
                                )
                            });
                        }
                    }
                }
                Msg::UpdateProgresso { lido, total } => {
                    self.update_progresso = Some((lido, total));
                }
                Msg::UpdateBaixado => {
                    self.update_progresso = None;
                    self.update_baixado = true;
                    // Registra a tag baixada; main.rs a converte em
                    // "update_aplicado_tag" depois de trocar o executável.
                    if let Some(rel) = &self.update_disponivel {
                        let mut cfg = carregar_ui_config();
                        cfg.insert("update_pendente".into(), serde_json::json!(rel.tag));
                        salvar_ui_config(&cfg);
                    }
                    som::tocar_fim();
                }
                Msg::UpdateErro(e) => {
                    self.verificando_update = false;
                    self.update_progresso = None;
                    self.janela_erro = Some(e);
                }
            }
        }

        // Verificação automática de atualizações ao abrir o app (silenciosa)
        if self.update_auto && !self.update_auto_feito {
            self.update_auto_feito = true;
            self.buscar_atualizacoes(false);
        }
        
        // (O fundo profundo é desenhado em `draw_neon_background`; pintar por
        // cima aqui esconderia as texturas e a luz.)
        
        // ===== TOP BAR =====
        let topo = egui::Panel::top("top_bar")
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base.gamma_multiply(0.96))
                .inner_margin(egui::Margin::symmetric(26, 10))
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Marca em bloco vermelho (cartaz)
                    pintar_marca(ui, &self.tema, 66.0, 31.0);
                    ui.add_space(13.0);
                    ui.vertical(|ui| {
                        ui.add_space(1.0);
                        ui.label(
                            egui::RichText::new("ARQUIVO REVOLUCIONÁRIO")
                                .font(fonte_display(21.0))
                                .color(self.tema.text_primary),
                        );
                        ui.horizontal(|ui| {
                            let (ponto, _) = ui.allocate_exact_size(egui::vec2(4.0, 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(ponto, 0.0, self.tema.neon_magenta);
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "BIBLIOTECA DIGITAL  //  EDIÇÃO {}",
                                    env!("CARGO_PKG_VERSION")
                                ))
                                .font(fonte_mono(8.5))
                                .color(self.tema.text_muted),
                            );
                        });
                    });
                    
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Selo de status (cartaz).
                        let (status_txt, status_cor) = if self.sync_pendente.is_some() || self.indice_pendente.is_some() {
                            ("SINCRONIZANDO", self.tema.neon_magenta)
                        } else if self.atividade.is_some() {
                            ("TRABALHANDO", self.tema.neon_magenta)
                        } else {
                            ("ACERVO ONLINE", self.tema.neon_cyan)
                        };
                        egui::Frame::NONE
                            .fill(self.tema.bg_elevated.gamma_multiply(0.9))
                            .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.12)))
                            .corner_radius(egui::CornerRadius::same(4))
                            .inner_margin(egui::Margin::symmetric(9, 5))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (dot, _) = ui.allocate_exact_size(egui::vec2(7.0, 7.0), egui::Sense::hover());
                                let pulso = (self.bg_time as f32 * 1.6).sin() * 0.5 + 0.5;
                                let d = ui.painter();
                                d.circle_filled(dot.center(), 2.4, self.tema.neon_cyan);
                                d.circle_stroke(
                                    dot.center(),
                                    3.0 + 4.0 * pulso,
                                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.35 * (1.0 - pulso))),
                                );
                                ui.label(
                                    egui::RichText::new(status_txt)
                                        .font(fonte_mono(8.5))
                                        .strong()
                                        .color(status_cor),
                                );
                            });
                        ui.add_space(10.0);
                        // Stats do acervo
                        if self.stats.1 > 0 {
                            let (ponto, _) = ui.allocate_exact_size(egui::vec2(4.0, 4.0), egui::Sense::hover());
                            ui.painter().rect_filled(ponto, 0.0, self.tema.neon_magenta);
                            ui.add_space(1.0);
                            ui.label(
                                egui::RichText::new(format!("{:02}/{} AUTORES", self.stats.0, self.stats.1))
                                    .font(fonte_mono(8.5))
                                    .color(self.tema.text_secondary),
                            );
                            ui.add_space(8.0);
                        }
                        
                        // Activity bar
                        if let Some((texto, frac)) = self.atividade.clone() {
                            ui.add_space(8.0);
                            let w = 250.0;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&texto).font(fonte_mono(9.0)).color(self.tema.text_secondary));
                                if frac < 0.0 {
                                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 5.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    let t = (ctx.input(|i| i.time) * 2.5).sin() * 0.5 + 0.5;
                                    let seg = (w * 0.35).clamp(50.0, 140.0);
                                    let x0 = rect.left() + t as f32 * (w - seg);
                                    p.rect_filled(rect, 0.0, self.tema.bg_elevated);
                                    p.rect_filled(
                                        egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x0 + seg, rect.bottom())),
                                        0.0,
                                        self.tema.neon_cyan,
                                    );
                                } else {
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(w)
                                            .desired_height(5.0)
                                            .text(egui::RichText::new(format!("{:.0}%", frac * 100.0)).font(fonte_mono(8.5)))
                                            .fill(self.tema.neon_cyan),
                                    );
                                }
                            });
                        }
                    });
                });
            });

        // Fio de impressão na base do cabeçalho + marcas vermelha e dourada.
        {
            let r = topo.response.rect;
            let p = ui.painter();
            p.hline(
                r.left()..=r.right(),
                r.bottom(),
                egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.09)),
            );
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(r.left(), r.bottom() - 1.0), egui::vec2(120.0, 2.0)),
                0.0,
                self.tema.neon_cyan,
            );
            p.rect_filled(
                egui::Rect::from_min_size(egui::pos2(r.left() + 124.0, r.bottom() - 1.0), egui::vec2(18.0, 2.0)),
                0.0,
                self.tema.neon_magenta,
            );
            // Estrela discreta no canto direito do fio.
            let cx = r.right() - 10.0;
            let cy = r.bottom();
            for i in 0..4 {
                let a = i as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
                p.line_segment(
                    [
                        egui::pos2(cx, cy),
                        egui::pos2(cx + 5.0 * a.cos(), cy + 5.0 * a.sin()),
                    ],
                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.25)),
                );
            }
        }
        
        // ===== SEARCH BAR (Catalog only) =====
        if matches!(self.aba, Aba::Catalogo) {
            egui::Panel::top("search_bar")
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_deep.gamma_multiply(0.80))
                    .inner_margin(egui::Margin::symmetric(24, 10))
                )
                .show(ui, |ui| {
                    let mut busca_focada = false;
                    let barra = egui::Frame::NONE
                        .fill(self.tema.bg_elevated.gamma_multiply(0.97))
                        .corner_radius(egui::CornerRadius::same(8))
                        .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.10)))
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .shadow(egui::epaint::Shadow {
                            color: egui::Color32::from_black_alpha(110),
                            offset: [0, 6],
                            blur: 24,
                            spread: 0,
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Lupa dentro de bloco vermelho (selo).
                                let (lupa_rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                                let p = ui.painter();
                                p.rect_filled(lupa_rect, 3.0, self.tema.neon_cyan);
                                let c = lupa_rect.center() - egui::vec2(1.5, 1.5);
                                p.circle_stroke(c, 5.0, egui::Stroke::new(1.8, self.tema.creme));
                                p.line_segment(
                                    [c + egui::vec2(3.8, 3.8), c + egui::vec2(8.0, 8.0)],
                                    egui::Stroke::new(2.0, self.tema.creme),
                                );
                                ui.add_space(4.0);
                                
                                let w_campo = (ui.available_width() - 180.0).max(140.0);
                                let resp_busca = ui.add(
                                    egui::TextEdit::singleline(&mut self.busca_global)
                                        .hint_text("Buscar autor, título, ano…")
                                        .font(fonte_mono(13.5))
                                        .desired_width(w_campo)
                                        .background_color(egui::Color32::TRANSPARENT)
                                        .margin(egui::Margin::symmetric(8, 6))
                                        .frame(egui::Frame::NONE)
                                );
                                busca_focada = resp_busca.has_focus();
                                if self.foco_busca {
                                    resp_busca.request_focus();
                                    self.foco_busca = false;
                                }
                                self.selecionar_tudo_com_ctrl_a(ui, &resp_busca, &self.busca_global);
                                if resp_busca.lost_focus()
                                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                                {
                                    self.pedir_obras_catalogo();
                                }
                                
                                if !self.busca_global.is_empty() {
                                    let (r, clear) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                                    let clear = clear.on_hover_cursor(egui::CursorIcon::PointingHand);
                                    let p = ui.painter();
                                    if clear.hovered() {
                                        p.circle_filled(r.center(), 11.0, self.tema.neon_cyan);
                                    }
                                    p.text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "×",
                                        fonte_mono(14.0),
                                        if clear.hovered() { self.tema.creme } else { self.tema.text_secondary },
                                    );
                                    if clear.clicked() {
                                        self.busca_global.clear();
                                        self.atualizar_view();
                                    }
                                } else {
                                    // Atalho em tecla física.
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(52.0, 22.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    p.rect_filled(r, 3.0, self.tema.bg_deep);
                                    p.rect_stroke(
                                        r,
                                        3.0,
                                        egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.16)),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "CTRL K",
                                        fonte_mono(8.0),
                                        self.tema.text_muted,
                                    );
                                }
                                
                                ui.add_space(8.0);
                                let (sep, _) = ui.allocate_exact_size(egui::vec2(1.0, 22.0), egui::Sense::hover());
                                ui.painter().rect_filled(sep, 0.0, self.tema.text_primary.gamma_multiply(0.12));
                                ui.add_space(8.0);
                                
                                let tem_limpar = !self.filtro_autor.is_empty()
                                    || !self.filtro_ano.is_empty()
                                    || !self.filtro_titulo.is_empty()
                                    || self.autor_selecionado.is_some()
                                    || !self.busca_global.is_empty();
                                if tem_limpar {
                                    let limpar = ui.add(
                                        egui::Button::new(
                                            egui::RichText::new("LIMPAR")
                                                .font(fonte_mono(9.0))
                                                .strong()
                                                .color(self.tema.neon_magenta),
                                        )
                                        .fill(egui::Color32::TRANSPARENT)
                                        .stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.35)))
                                        .corner_radius(egui::CornerRadius::same(4))
                                        .min_size(egui::vec2(68.0, 26.0)),
                                    );
                                    if limpar.clicked() {
                                        self.filtro_autor.clear();
                                        self.filtro_ano.clear();
                                        self.filtro_titulo.clear();
                                        self.busca_global.clear();
                                        self.anos_autor.clear();
                                        self.autor_selecionado = None;
                                        self.atualizar_view();
                                    }
                                } else {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        ui.label(
                                            egui::RichText::new("ENTER ↵")
                                                .font(fonte_mono(8.0))
                                                .color(self.tema.text_dim),
                                        );
                                    });
                                }
                            });
                        });

                    // Fio vermelho, luz de varredura e contorno de foco na busca.
                    let br = barra.response.rect;
                    let p = ui.painter();
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            br.left_top(),
                            egui::pos2(br.left() + 4.0, br.top()),
                            egui::pos2(br.left() + 4.0, br.bottom()),
                            br.left_bottom(),
                        ],
                        self.tema.neon_cyan,
                        egui::Stroke::NONE,
                    ));
                    if busca_focada {
                        p.rect_stroke(
                            br.expand(1.5),
                            egui::CornerRadius::same(9),
                            egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.65)),
                            egui::StrokeKind::Outside,
                        );
                    }
                    let pulso = (self.bg_time as f32 * 1.1).sin() * 0.5 + 0.5;
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(br.left() + 4.0, br.bottom() - 2.0),
                            egui::vec2(br.width() * (0.2 + 0.5 * pulso), 2.0),
                        ),
                        0.0,
                        self.tema.neon_cyan.gamma_multiply(0.25 + 0.35 * pulso),
                    );
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(br.right() - 64.0, br.bottom() - 2.0),
                            egui::vec2(64.0, 2.0),
                        ),
                        0.0,
                        self.tema.neon_magenta,
                    );

                    // Chips de filtros ativos.
                    let tem_ativos = self.autor_selecionado.is_some()
                        || !self.filtro_ano.is_empty()
                        || (!self.filtro_titulo.trim().is_empty() && self.autor_selecionado.is_none())
                        || self.busca_global.trim().len() >= 2;
                    if tem_ativos {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(7.0, 4.0);
                            let (marca, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                            ui.painter().rect_filled(marca, 0.0, self.tema.neon_magenta);
                            ui.label(
                                egui::RichText::new("FILTROS ATIVOS")
                                    .font(fonte_mono(8.0))
                                    .color(self.tema.text_dim),
                            );
                            ui.add_space(2.0);
                            if let Some(autor) = self.autor_selecionado.clone() {
                                let curto = if autor.chars().count() > 26 {
                                    format!("{}…", autor.chars().take(25).collect::<String>())
                                } else { autor };
                                if chip_remover(ui, &format!("AUTOR · {}", curto.to_uppercase()), &self.tema) {
                                    self.autor_selecionado = None;
                                    self.filtro_autor.clear();
                                    self.filtro_ano.clear();
                                    self.anos_autor.clear();
                                    self.atualizar_view();
                                }
                            }
                            if !self.filtro_ano.is_empty() && self.filtro_ano != "Todos os Anos" {
                                let ano = self.filtro_ano.clone();
                                if chip_remover(ui, &format!("ANO · {ano}"), &self.tema) {
                                    self.filtro_ano.clear();
                                    self.pedir_obras_catalogo();
                                }
                            }
                            if !self.filtro_titulo.trim().is_empty() {
                                let t = self.filtro_titulo.trim().to_uppercase();
                                let curto = if t.chars().count() > 24 {
                                    format!("{}…", t.chars().take(23).collect::<String>())
                                } else { t };
                                if chip_remover(ui, &format!("TÍTULO · {curto}"), &self.tema) {
                                    self.filtro_titulo.clear();
                                    self.pedir_obras_catalogo();
                                }
                            }
                            if self.busca_global.trim().len() >= 2 {
                                let t = self.busca_global.trim().to_uppercase();
                                let curto = if t.chars().count() > 24 {
                                    format!("{}…", t.chars().take(23).collect::<String>())
                                } else { t };
                                if chip_remover(ui, &format!("BUSCA · {curto}"), &self.tema) {
                                    self.busca_global.clear();
                                    self.atualizar_view();
                                }
                            }
                        });
                    }
                });
        }
        
        // ===== SIDEBAR =====
        let recolhida = self.sidebar_recolhida;
        let largura_sidebar = if recolhida { 72.0 } else { 240.0 };
        egui::Panel::left("sidebar")
            .exact_size(largura_sidebar)
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base.gamma_multiply(0.94))
                .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.08)))
                .inner_margin(egui::Margin::symmetric(if recolhida { 10 } else { 16 }, 12))
            )
            .show(ui, |ui| {
                // Espaçamento compacto: no tamanho padrão da janela
                // (1240×780) todas as ações e o rodapé precisam caber.
                ui.spacing_mut().item_spacing.y = 3.0;

                // Dobrar / desdobrar painel
                ui.horizontal(|ui| {
                    if recolhida {
                        ui.centered_and_justified(|ui| {
                            if self
                                .botao_lateral(ui, "»")
                                .on_hover_text("Expandir barra lateral")
                                .clicked()
                            {
                                self.sidebar_recolhida = false;
                            }
                        });
                    } else {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if self
                                .botao_lateral(ui, "«")
                                .on_hover_text("Recolher barra lateral")
                                .clicked()
                            {
                                self.sidebar_recolhida = true;
                            }
                            ui.label(
                                egui::RichText::new("PAINEL")
                                    .font(fonte_mono(7.5))
                                    .color(self.tema.text_dim),
                            );
                        });
                    }
                });

                // Marca
                ui.vertical_centered(|ui| {
                    ui.add_space(if recolhida { 4.0 } else { 8.0 });
                    if recolhida {
                        pintar_marca(ui, &self.tema, 46.0, 24.0);
                    } else {
                        pintar_marca(ui, &self.tema, 94.0, 40.0);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("★").font(fonte_mono(8.0)).color(self.tema.neon_magenta));
                            ui.label(
                                egui::RichText::new("BIBLIOTECA")
                                    .font(fonte_mono(8.0))
                                    .strong()
                                    .color(self.tema.text_secondary),
                            );
                            ui.label(egui::RichText::new("★").font(fonte_mono(8.0)).color(self.tema.neon_magenta));
                        });
                    }
                    ui.add_space(if recolhida { 8.0 } else { 10.0 });
                    
                    // Fio de impressão com marca vermelha central
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.hline(
                        rect.left() + 4.0..=rect.right() - 4.0,
                        rect.center().y,
                        egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.12)),
                    );
                    let meio = rect.center().x;
                    p.hline(
                        meio - 22.0..=meio + 22.0,
                        rect.center().y,
                        egui::Stroke::new(2.0, self.tema.neon_cyan),
                    );
                    let (diamante, _) = ui.allocate_exact_size(egui::vec2(4.0, 4.0), egui::Sense::hover());
                    let _ = diamante;
                    ui.add_space(if recolhida { 8.0 } else { 10.0 });
                });
                
                // Nav
                let nav_items = [
                    (Aba::Catalogo, Icone::Catalogo, "Catálogo", "Buscar e baixar obras"),
                    (Aba::Downloads, Icone::Downloads, "Downloads", "Arquivos locais"),
                ];
                
                for (aba, icone, titulo, desc) in nav_items {
                    let ativo = self.aba == aba;
                    let resp = linha_nav(ui, icone, titulo, ativo, &self.tema, recolhida);
                    let resp = resp.on_hover_text(desc);
                    if resp.clicked() {
                        self.aba = aba;
                        self.tempo_pagina = 0.0;
                        self.atualizar_view();
                    }
                    ui.add_space(3.0);
                }
                
                ui.add_space(if recolhida { 6.0 } else { 10.0 });

                // Formato global de download
                if recolhida {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.rect_filled(r, 3.0, self.tema.bg_elevated);
                    p.rect_stroke(r, 3.0, egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.45)), egui::StrokeKind::Inside);
                    p.text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        &self.formato,
                        fonte_mono(9.0),
                        self.tema.neon_magenta,
                    );
                    resp.on_hover_text(format!("Formato global: {}", self.formato));
                } else {
                    ui.horizontal(|ui| {
                        let (marca, _) = ui.allocate_exact_size(egui::vec2(4.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(marca, 0.0, self.tema.neon_magenta);
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("FORMATO DE DOWNLOAD")
                                .font(fonte_mono(8.0))
                                .strong()
                                .color(self.tema.text_muted),
                        );
                    });
                    ui.add_space(4.0);
                    let mut sel = self.formato.clone();
                    egui::ComboBox::from_id_salt("fmt_sidebar")
                        .selected_text(
                            egui::RichText::new(&sel)
                                .font(fonte_mono(11.0))
                                .strong()
                                .color(self.tema.neon_magenta),
                        )
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for f in crate::converter::FORMATOS {
                                ui.selectable_value(&mut sel, f.to_string(), f);
                            }
                        });
                    if sel != self.formato {
                        self.mudar_formato(&sel);
                    }
                    ui.add_space(2.0);
                    ui.label(
                        egui::RichText::new("Os próximos downloads usarão este formato.")
                            .font(fonte_mono(8.0))
                            .color(self.tema.text_dim),
                    );
                }

                ui.add_space(if recolhida { 8.0 } else { 12.0 });
                
                // Divider
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
                let p = ui.painter();
                p.hline(
                    rect.left()..=rect.right(),
                    rect.center().y,
                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.10)),
                );
                p.hline(
                    rect.left()..=rect.left() + 22.0,
                    rect.center().y,
                    egui::Stroke::new(2.0, self.tema.neon_cyan.gamma_multiply(0.9)),
                );
                ui.add_space(if recolhida { 8.0 } else { 10.0 });
                
                // Actions
                if !recolhida {
                    ui.horizontal(|ui| {
                        let (marca, _) = ui.allocate_exact_size(egui::vec2(4.0, 10.0), egui::Sense::hover());
                        ui.painter().rect_filled(marca, 0.0, self.tema.neon_magenta);
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("AÇÕES")
                                .font(fonte_mono(8.0))
                                .strong()
                                .color(self.tema.text_muted),
                        );
                    });
                    ui.add_space(6.0);
                }
                
                let actions = [
                    (Icone::Sincronizar, "Sincronizar"),
                    (Icone::Indexar, "Indexar acervo"),
                    (Icone::Kindle, "Kindle"),
                    (Icone::Config, "Configurações"),
                ];
                
                for (icone, label) in actions {
                    let resp = linha_acao(ui, icone, label, &self.tema, recolhida);
                    if resp.clicked() {
                        match label {
                            "Sincronizar" => self.alternar_sync(),
                            "Indexar acervo" => self.alternar_indice(),
                            "Kindle" => self.abrir_config_kindle(),
                            "Configurações" => self.janela_ui = true,
                            _ => {}
                        }
                    }
                    ui.add_space(3.0);
                }
                
                if let Some(_) = &self.sync_pendente {
                    ui.add_space(6.0);
                    if recolhida {
                        ui.centered_and_justified(|ui| { ui.spinner(); });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new("Sincronizando...").font(fonte_mono(9.0)).color(self.tema.neon_magenta));
                        });
                    }
                }
                if let Some(_) = &self.indice_pendente {
                    ui.add_space(6.0);
                    if recolhida {
                        ui.centered_and_justified(|ui| { ui.spinner(); });
                    } else {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new("Indexando títulos...").font(fonte_mono(9.0)).color(self.tema.neon_magenta));
                        });
                    }
                }

                // Rodapé fixo: resumo do acervo, versão e composição construtivista.
                let restante = ui.available_rect_before_wrap();
                if restante.height() > 38.0 {
                    let alt = restante.height().min(58.0);
                    let base = egui::Rect::from_min_size(
                        egui::pos2(restante.left(), restante.bottom() - alt),
                        egui::vec2(restante.width(), alt),
                    );
                    let p = ui.painter();
                    // Fio superior
                    p.hline(
                        base.left()..=base.right(),
                        base.top() + 2.0,
                        egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.12)),
                    );
                    p.hline(
                        base.left()..=base.left() + base.width() * 0.34,
                        base.top() + 2.0,
                        egui::Stroke::new(2.0, self.tema.neon_cyan),
                    );
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(base.left() + base.width() * 0.34 + 4.0, base.top() + 1.0),
                            egui::vec2(6.0, 2.0),
                        ),
                        0.0,
                        self.tema.neon_magenta,
                    );

                    if recolhida {
                        p.text(
                            egui::pos2(base.center().x, base.bottom() - 8.0),
                            egui::Align2::CENTER_BOTTOM,
                            format!("v{}", env!("CARGO_PKG_VERSION")),
                            fonte_mono(8.0),
                            self.tema.text_muted,
                        );
                        let c = egui::pos2(base.center().x, base.top() + alt * 0.42);
                        p.circle_stroke(c, 12.0, egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.6)));
                        p.line_segment(
                            [c + egui::vec2(-8.0, 8.0), c + egui::vec2(8.0, -8.0)],
                            egui::Stroke::new(1.5, self.tema.neon_cyan),
                        );
                        p.circle_filled(c, 2.5, self.tema.neon_magenta);
                    } else {
                        // Monograma geométrico à direita.
                        let c = egui::pos2(base.right() - 20.0, base.top() + alt * 0.56);
                        p.circle_stroke(c, 16.0, egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.26)));
                        p.circle_stroke(c, 10.0, egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.65)));
                        p.line_segment(
                            [c + egui::vec2(-13.0, 11.0), c + egui::vec2(13.0, -11.0)],
                            egui::Stroke::new(1.5, self.tema.neon_cyan.gamma_multiply(0.85)),
                        );
                        p.circle_filled(c, 2.5, self.tema.neon_magenta);

                        p.text(
                            egui::pos2(base.left() + 2.0, base.top() + 12.0),
                            egui::Align2::LEFT_TOP,
                            "MIA LAUNCHER",
                            fonte_display(18.0),
                            self.tema.text_primary.gamma_multiply(0.9),
                        );
                        p.text(
                            egui::pos2(base.left() + 2.0, base.top() + 32.0),
                            egui::Align2::LEFT_TOP,
                            format!("EDIÇÃO {}  //  {} OBRA(S)", env!("CARGO_PKG_VERSION"), self.obras.len()),
                            fonte_mono(7.5),
                            self.tema.neon_magenta.gamma_multiply(0.9),
                        );
                        p.text(
                            egui::pos2(base.left() + 2.0, base.top() + 43.0),
                            egui::Align2::LEFT_TOP,
                            "ARQUIVO LOCAL · SÉRIE HISTÓRICA",
                            fonte_mono(7.0),
                            self.tema.text_dim,
                        );
                    }
                }
            });
        
        // ===== CENTRAL PANEL =====
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    // Sem preenchimento: o fundo (gradiente, geometria e luz)
                    // aparece atrás da grade, dando profundidade.
                    .inner_margin(egui::Margin::symmetric(40, 0)),
            )
            .show(ui, |ui| {
                // ===== CABEÇALHO DE PÁGINA (cartaz) =====
                ui.add_space(12.0);
                let (titulo_pagina, numero_secao, chamada) = match self.aba {
                    Aba::Catalogo => {
                        if let Some(autor) = &self.autor_selecionado {
                            (format!("AUTOR / {}", autor.to_uppercase()), "01", "OBRAS REUNIDAS DO AUTOR SELECIONADO")
                        } else {
                            ("CATÁLOGO".to_string(), "01", "ACERVO MARXISTA INTERNACIONAL EM PORTUGUÊS")
                        }
                    }
                    Aba::Downloads => ("DOWNLOADS".to_string(), "02", "ARQUIVOS BAIXADOS NESTE COMPUTADOR"),
                };
                let tam_titulo = if titulo_pagina.chars().count() > 30 {
                    26.0
                } else if titulo_pagina.chars().count() > 18 {
                    32.0
                } else {
                    38.0
                };
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.label(
                            egui::RichText::new(titulo_pagina)
                                .font(fonte_display(tam_titulo))
                                .color(self.tema.text_primary),
                        );
                        ui.horizontal(|ui| {
                            let (barra, _) = ui.allocate_exact_size(egui::vec2(28.0, 2.0), egui::Sense::hover());
                            ui.painter().rect_filled(barra, 0.0, self.tema.neon_cyan);
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(chamada)
                                    .font(fonte_mono(7.5))
                                    .color(self.tema.neon_magenta),
                            );
                            ui.label(egui::RichText::new("·").font(fonte_mono(7.5)).color(self.tema.text_dim));
                            ui.label(
                                egui::RichText::new(self.subtitulo.to_uppercase())
                                    .font(fonte_mono(7.5))
                                    .color(self.tema.text_dim),
                            );
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(numero_secao)
                                .font(fonte_display(50.0))
                                .color(self.tema.neon_cyan.gamma_multiply(0.42)),
                        );
                        let (risco, _) = ui.allocate_exact_size(egui::vec2(1.0, 34.0), egui::Sense::hover());
                        ui.painter().rect_filled(risco, 0.0, self.tema.text_primary.gamma_multiply(0.12));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("SEÇÃO")
                                .font(fonte_mono(7.5))
                                .color(self.tema.text_dim),
                        );
                    });
                });
                ui.add_space(8.0);

                // Controls panel (Catalog only)
                if matches!(self.aba, Aba::Catalogo) {
                    let filtros = egui::Frame::NONE
                        .fill(self.tema.bg_elevated.gamma_multiply(0.82))
                        .corner_radius(egui::CornerRadius::same(8))
                        .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.08)))
                        .inner_margin(egui::Margin::symmetric(18, 8))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width().max(200.0));
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.horizontal_wrapped(|ui| {
                                // Autor filter
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("AUTOR").font(fonte_mono(7.5)).strong().color(self.tema.text_muted));
                                    ui.horizontal(|ui| {
                                        let resp_autor = ui.add(
                                            egui::TextEdit::singleline(&mut self.filtro_autor)
                                                .hint_text("Filtrar autor…")
                                                .desired_width(125.0)
                                                .font(fonte_mono(11.0))
                                                .background_color(self.tema.bg_deep.gamma_multiply(0.8))
                                                .margin(egui::Margin::symmetric(8, 4))
                                        );
                                        self.selecionar_tudo_com_ctrl_a(ui, &resp_autor, &self.filtro_autor);
                                        if ui.add(self.neon_button("Filtrar", false, true)).clicked() {
                                            self.filtrar_autor();
                                        }
                                        self.autocomplete(ui, &resp_autor, Sugestao::Autor);
                                    });
                                });
                                
                                ui.add_space(10.0);
                                let (sep, _) = ui.allocate_exact_size(egui::vec2(1.0, 34.0), egui::Sense::hover());
                                ui.painter().rect_filled(sep, 0.0, self.tema.text_primary.gamma_multiply(0.09));
                                ui.add_space(10.0);
                                
                                // Year dropdown
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("ANO").font(fonte_mono(7.5)).strong().color(self.tema.text_muted));
                                    let rotulo_ano = if self.filtro_ano.is_empty() { "Todos os Anos".to_string() } else { self.filtro_ano.clone() };
                                    egui::ComboBox::from_id_salt("filtro_ano")
                                        .selected_text(egui::RichText::new(&rotulo_ano).font(fonte_mono(11.0)).color(self.tema.neon_magenta))
                                        .width(98.0)
                                        .show_ui(ui, |ui| {
                                            if ui.selectable_label(self.filtro_ano.is_empty(), "Todos os Anos").clicked() {
                                                self.filtro_ano.clear();
                                                self.pedir_obras_catalogo();
                                            }
                                            for ano in self.anos_autor.clone() {
                                                if ui.selectable_label(self.filtro_ano == ano, &ano).clicked() {
                                                    self.filtro_ano = ano;
                                                    self.pedir_obras_catalogo();
                                                }
                                            }
                                        });
                                });
                                
                                ui.add_space(10.0);
                                let (sep, _) = ui.allocate_exact_size(egui::vec2(1.0, 34.0), egui::Sense::hover());
                                ui.painter().rect_filled(sep, 0.0, self.tema.text_primary.gamma_multiply(0.09));
                                ui.add_space(10.0);
                                
                                // Title filter
                                ui.vertical(|ui| {
                                    ui.label(egui::RichText::new("TÍTULO").font(fonte_mono(7.5)).strong().color(self.tema.text_muted));
                                    ui.horizontal(|ui| {
                                        let resp_titulo = ui.add(
                                            egui::TextEdit::singleline(&mut self.filtro_titulo)
                                                .hint_text("Filtrar título…")
                                                .desired_width(145.0)
                                                .font(fonte_mono(11.0))
                                                .background_color(self.tema.bg_deep.gamma_multiply(0.8))
                                                .margin(egui::Margin::symmetric(8, 4))
                                        );
                                        self.selecionar_tudo_com_ctrl_a(ui, &resp_titulo, &self.filtro_titulo);
                                        if ui.add(self.neon_button("Buscar", true, true)).clicked() {
                                            self.pedir_obras_catalogo();
                                        }
                                        self.autocomplete(ui, &resp_titulo, Sugestao::Titulo);
                                    });
                                });
                            });
                        });

                    // Marca vermelha + detalhe dourado no painel de filtros.
                    {
                        let r = filtros.response.rect;
                        let p = ui.painter();
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                r.left_top(),
                                egui::pos2(r.left() + 4.0, r.top()),
                                egui::pos2(r.left() + 4.0, r.bottom()),
                                r.left_bottom(),
                            ],
                            self.tema.neon_cyan,
                            egui::Stroke::NONE,
                        ));
                        p.rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(r.left() + 4.0, r.top()),
                                egui::vec2(r.width() - 4.0, 1.5),
                            ),
                            0.0,
                            self.tema.neon_magenta.gamma_multiply(0.55),
                        );
                        // Cantonete direita (detalhe gráfico).
                        p.line_segment(
                            [egui::pos2(r.right() - 14.0, r.bottom() - 4.0), egui::pos2(r.right() - 4.0, r.bottom() - 4.0)],
                            egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.22)),
                        );
                        p.line_segment(
                            [egui::pos2(r.right() - 4.0, r.bottom() - 14.0), egui::pos2(r.right() - 4.0, r.bottom() - 4.0)],
                            egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.22)),
                        );
                    }
                    ui.add_space(10.0);
                } else {
                    ui.label(egui::RichText::new(format!("Arquivos em {}", paths::pasta_docs().display())).font(fonte_mono(9.0)).color(self.tema.text_muted));
                    ui.add_space(10.0);
                }
                
                // Pagination
                if !self.obras.is_empty() {
                    let total_paginas = self.obras.len().div_ceil(POR_PAGINA).max(1);
                    self.pagina = self.pagina.min(total_paginas - 1);
                    ui.horizontal(|ui| {
                        // Selo quadrado com o total de obras.
                        let (quad, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(quad, 2.0, self.tema.neon_cyan);
                        p.rect_filled(
                            egui::Rect::from_min_size(egui::pos2(quad.left(), quad.top()), egui::vec2(quad.width(), 1.5)),
                            0.0,
                            self.tema.neon_magenta,
                        );
                        p.text(
                            quad.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{:02}", self.obras.len().min(99)),
                            fonte_mono(9.0),
                            self.tema.creme,
                        );
                        ui.add_space(5.0);
                        ui.label(
                            egui::RichText::new("OBRAS")
                                .font(fonte_mono(8.0))
                                .color(self.tema.text_muted),
                        );
                        ui.add_space(10.0);
                        let (risco, _) = ui.allocate_exact_size(egui::vec2(1.0, 12.0), egui::Sense::hover());
                        ui.painter().rect_filled(risco, 0.0, self.tema.text_primary.gamma_multiply(0.14));
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("PÁGINA")
                                .font(fonte_mono(8.0))
                                .color(self.tema.text_muted),
                        );
                        ui.label(
                            egui::RichText::new(format!("{:02}", self.pagina + 1))
                                .font(fonte_display(20.0))
                                .color(self.tema.neon_magenta),
                        );
                        ui.label(
                            egui::RichText::new(format!("/ {:02}", total_paginas))
                                .font(fonte_mono(8.0))
                                .color(self.tema.text_dim),
                        );
                        ui.add_space(16.0);

                        let window = 2;
                        let start = self.pagina.saturating_sub(window);
                        let end = (self.pagina + window + 1).min(total_paginas);
                        let mut pages: Vec<usize> = (start..end).collect();
                        if start > 0 { pages.insert(0, 0); pages.insert(1, usize::MAX); }
                        if end < total_paginas { pages.push(usize::MAX); pages.push(total_paginas - 1); }
                        if self.pagina > 0 {
                            if ui.add(self.neon_button("‹", false, true).min_size(egui::vec2(26.0, 26.0))).clicked() {
                                self.pagina -= 1;
                                self.tempo_pagina = 0.0;
                                self.pedir_capas_pagina();
                            }
                        }
                        for p in pages {
                            if p == usize::MAX {
                                ui.label(egui::RichText::new("…").font(fonte_mono(9.0)).color(self.tema.text_dim));
                            } else {
                                let active = p == self.pagina;
                                let (r, resp) = ui.allocate_exact_size(egui::vec2(28.0, 26.0), egui::Sense::click());
                                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                                let pt = ui.painter();
                                let label = (p + 1).to_string();
                                if active {
                                    let pulso = (self.bg_time as f32 * 1.3).sin() * 0.5 + 0.5;
                                    pt.add(egui::Shape::convex_polygon(
                                        vec![
                                            r.left_top(),
                                            r.right_top(),
                                            egui::pos2(r.right(), r.bottom() - 5.0),
                                            egui::pos2(r.right() - 5.0, r.bottom()),
                                            r.left_bottom(),
                                        ],
                                        self.tema.neon_cyan,
                                        egui::Stroke::NONE,
                                    ));
                                    pt.rect_filled(
                                        egui::Rect::from_min_size(
                                            egui::pos2(r.left(), r.top()),
                                            egui::vec2(r.width(), 1.5),
                                        ),
                                        0.0,
                                        self.tema.neon_magenta,
                                    );
                                    pt.text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &label,
                                        fonte_mono(10.0),
                                        self.tema.creme,
                                    );
                                    pt.rect_stroke(
                                        r.expand(1.5),
                                        3.0,
                                        egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.12 + 0.20 * pulso)),
                                        egui::StrokeKind::Outside,
                                    );
                                } else {
                                    if resp.hovered() {
                                        pt.rect_filled(r, 3.0, self.tema.bg_glass);
                                        pt.rect_stroke(
                                            r,
                                            3.0,
                                            egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.45)),
                                            egui::StrokeKind::Inside,
                                        );
                                    }
                                    pt.text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        &label,
                                        fonte_mono(10.0),
                                        if resp.hovered() { self.tema.creme } else { self.tema.text_secondary },
                                    );
                                    if resp.clicked() {
                                        self.pagina = p;
                                        self.tempo_pagina = 0.0;
                                        self.pedir_capas_pagina();
                                    }
                                }
                            }
                        }
                        if self.pagina + 1 < total_paginas {
                            if ui.add(self.neon_button("›", false, true).min_size(egui::vec2(26.0, 26.0))).clicked() {
                                self.pagina += 1;
                                self.tempo_pagina = 0.0;
                                self.pedir_capas_pagina();
                            }
                        }
                    });
                    ui.add_space(10.0);
                }
                
                // Grid
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        let gap = 16.0;
                        // "Preencher linha": usa toda a largura disponível e
                        // adiciona colunas conforme o espaço horizontal cresce,
                        // respeitando uma largura mínima confortável por card.
                        // A margem lateral já vem do CentralPanel (simétrica),
                        // então os cards ficam equidistantes das duas bordas.
                        let avail = ui.available_width().max(1.0);
                        let min_card = 140.0;
                        let cols = (((avail + gap) / (min_card + gap)).floor() as usize).max(1);
                        let card_w =
                            (avail - cols.saturating_sub(1) as f32 * gap) / cols as f32;
                        
                        let start = self.pagina * POR_PAGINA;
                        let end = (start + POR_PAGINA).min(self.obras.len());
                        let mut first_row = true;
                        let mut idx = start;
                        
                        while idx < end {
                            if !first_row {
                                // Prateleira: fio de impressão + marca vermelha.
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
                                let p = ui.painter();
                                let y = rect.center().y;
                                p.hline(
                                    rect.left()..=rect.right(),
                                    y,
                                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.05)),
                                );
                                p.hline(
                                    rect.left()..=rect.left() + 26.0,
                                    y,
                                    egui::Stroke::new(2.0, self.tema.neon_cyan.gamma_multiply(0.8)),
                                );
                                p.circle_filled(
                                    egui::pos2(rect.right() - 4.0, y),
                                    1.5,
                                    self.tema.neon_magenta.gamma_multiply(0.6),
                                );
                                ui.add_space(8.0);
                            }
                            first_row = false;
                            
                            let cols_this = (end - idx).min(cols);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols_this {
                                    if idx >= end { break; }
                                    self.card_ui(ui, idx, card_w);
                                    idx += 1;
                                }
                            });
                            ui.add_space(12.0);
                        }
                        
                        if self.obras.is_empty() {
                            ui.add_space(90.0);
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    let (emblema, _) = ui.allocate_exact_size(
                                        egui::vec2(190.0, 130.0),
                                        egui::Sense::hover(),
                                    );
                                    pintar_emblema(ui.painter(), emblema, &self.tema);
                                    ui.add_space(16.0);
                                    ui.label(egui::RichText::new("Nenhuma obra encontrada").size(18.0).color(self.tema.text_secondary));
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new("Ajuste os filtros ou sincronize o acervo").size(12.0).color(self.tema.text_dim));
                                });
                            });
                        }
                    });
            });
        
        // Modals
        self.janelas(&ctx);

        // Textura e vinheta por cima de tudo (dão matéria à interface).
        self.overlay_atmosfera(&ctx);
    }
}








