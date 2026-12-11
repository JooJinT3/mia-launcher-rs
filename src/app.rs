//! MIA Launcher — Neon Minimalist Library Interface
use crate::config::*;
use crate::covers;
use crate::credentials;
use crate::db;
use crate::kindle::{self};
use crate::paths;
use crate::site;
use crate::som;
use crate::text::*;
use crate::updater;
use crate::works::{self};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use fastrand::Rng;

// ------------------------------------------------------------------ data structures
#[derive(Clone, Debug)]
struct CardObra {
    id: i64,
    autor: String,
    titulo: String,
    ano: String,
    url: String,
    capa_url: String,
    fmt: Option<String>,
    caminho_local: Option<PathBuf>,
}

impl CardObra {
    fn de_obra(o: &Obra) -> Self {
        let mut caminho = None;
        for fmt in paths::FORMATOS {
            let p = paths::pasta_formato(fmt).join(format!("{} - {} - {}.{}", o.autor, o.ano, o.titulo, fmt.to_lowercase()));
            if p.exists() {
                caminho = Some(p);
                break;
            }
        }
        Self {
            id: o.id,
            autor: o.autor.clone(),
            titulo: o.titulo.clone(),
            ano: o.ano.clone(),
            url: o.url.clone(),
            capa_url: o.capa_url.clone(),
            fmt: None,
            caminho_local: caminho,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Aba {
    Catalogo,
    Downloads,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Sugestao {
    Autor,
    Titulo,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Ok(String),
    Falha(String),
    Autores(HashMap<String, String>),
    Obras(Vec<CardObra>),
    Anos(Vec<String>),
    DownloadOk { fmt: String },
    DownloadFalha(String),
    CapaPronta { chave: String, img: egui::ColorImage },
    SyncProgresso(String),
    SyncFim(usize, usize, Vec<String>),
    AtivInicio { texto: String },
    AtivProgresso { texto: String, frac: f32 },
    AtivFim,
    UpdateResultado(crate::updater::Release),
    UpdateErro(String),
}

// ------------------------------------------------------------------ NEON THEME
#[derive(Clone)]
pub struct Tema {
    // Core palette - deep dark with neon accents
    pub bg_deep: egui::Color32,        // #050508 - deepest background
    pub bg_base: egui::Color32,        // #0A0A0F - main surface
    pub bg_elevated: egui::Color32,    // #101018 - cards, panels
    pub bg_glass: egui::Color32,       // #151520 with alpha - glassmorphism
    
    // Neon accents (UNI FAN inspired)
    pub neon_cyan: egui::Color32,      // #00F5FF - primary neon
    pub neon_magenta: egui::Color32,   // #FF00FF - secondary neon  
    pub neon_amber: egui::Color32,     // #FFB800 - warm accent
    pub neon_green: egui::Color32,     // #00FF88 - success
    
    // Text hierarchy
    pub text_primary: egui::Color32,   // #FFFFFF - pure white
    pub text_secondary: egui::Color32, // #A0A0B8 - muted
    pub text_muted: egui::Color32,     // #606080 - very muted
    pub text_dim: egui::Color32,       // #404060 - barely visible
    
    // Functional
    pub success: egui::Color32,
    pub warning: egui::Color32,
    pub error: egui::Color32,
    
    // Config
    pub opacity_bg: f32,
    pub bg_image: String,
    pub show_recommendations: bool,
    pub neon_intensity: f32,           // 0.0 - 1.0
    pub animate_bg: bool,
    
    // Legacy compatibility
    pub sidebar: egui::Color32,
    pub painel: egui::Color32,
    pub card: egui::Color32,
    pub vermelho: egui::Color32,
    pub creme: egui::Color32,
    pub texto_sec: egui::Color32,
}

impl Tema {
    pub fn de_config(cfg: &serde_json::Map<String, serde_json::Value>) -> Self {
        Self {
            // Preto profundo (base UJR)
            bg_deep: cor(cfg, "bg_deep", 0x070707),
            bg_base: cor(cfg, "bg_base", 0x0D0D0D),
            bg_elevated: cor(cfg, "bg_elevated", 0x161616),
            bg_glass: cor(cfg, "bg_glass", 0x202020),
            
            // Paleta UJR: vermelho, dourado, preto e creme
            neon_cyan: cor(cfg, "neon_cyan", 0xD00000),
            neon_magenta: cor(cfg, "neon_magenta", 0xFFC400),
            neon_amber: cor(cfg, "neon_amber", 0xFFB000),
            neon_green: cor(cfg, "neon_green", 0xF2EDE4),
            
            text_primary: cor(cfg, "text_primary", 0xF5F1E8),
            text_secondary: cor(cfg, "text_secondary", 0xC9C2B4),
            text_muted: cor(cfg, "text_muted", 0x8A847A),
            text_dim: cor(cfg, "text_dim", 0x555049),
            
            success: cor(cfg, "success", 0xFFC400),
            warning: cor(cfg, "warning", 0xFF8A00),
            error: cor(cfg, "error", 0xFF4A3A),
            
            opacity_bg: get_f64(cfg, "opacity_bg", 0.03) as f32,
            bg_image: get_str(cfg, "bg_image"),
            show_recommendations: get_bool(cfg, "show_recommendations", true),
            neon_intensity: get_f64(cfg, "neon_intensity", 0.6) as f32,
            animate_bg: get_bool(cfg, "animate_bg", true),
            
            // Legacy
            sidebar: cor(cfg, "cor_sidebar", 0x0D0D0D),
            painel: cor(cfg, "cor_painel", 0x161616),
            card: cor(cfg, "cor_card", 0x202020),
            vermelho: cor(cfg, "cor_vermelho", 0xD00000),
            creme: cor(cfg, "cor_creme", 0xF2EDE4),
            texto_sec: cor(cfg, "cor_texto_sec", 0xC9C2B4),
        }
    }
    
    pub fn salvar(&self) {
        let mut cfg = carregar_ui_config();
        cfg.insert("bg_deep".into(), serde_json::json!(self.bg_deep.to_hex()));
        cfg.insert("bg_base".into(), serde_json::json!(self.bg_base.to_hex()));
        cfg.insert("bg_elevated".into(), serde_json::json!(self.bg_elevated.to_hex()));
        cfg.insert("bg_glass".into(), serde_json::json!(self.bg_glass.to_hex()));
        cfg.insert("neon_cyan".into(), serde_json::json!(self.neon_cyan.to_hex()));
        cfg.insert("neon_magenta".into(), serde_json::json!(self.neon_magenta.to_hex()));
        cfg.insert("neon_amber".into(), serde_json::json!(self.neon_amber.to_hex()));
        cfg.insert("neon_green".into(), serde_json::json!(self.neon_green.to_hex()));
        cfg.insert("text_primary".into(), serde_json::json!(self.text_primary.to_hex()));
        cfg.insert("text_secondary".into(), serde_json::json!(self.text_secondary.to_hex()));
        cfg.insert("text_muted".into(), serde_json::json!(self.text_muted.to_hex()));
        cfg.insert("text_dim".into(), serde_json::json!(self.text_dim.to_hex()));
        cfg.insert("success".into(), serde_json::json!(self.success.to_hex()));
        cfg.insert("warning".into(), serde_json::json!(self.warning.to_hex()));
        cfg.insert("error".into(), serde_json::json!(self.error.to_hex()));
        cfg.insert("opacity_bg".into(), serde_json::json!(self.opacity_bg));
        cfg.insert("bg_image".into(), serde_json::json!(self.bg_image.clone()));
        cfg.insert("show_recommendations".into(), serde_json::json!(self.show_recommendations));
        cfg.insert("neon_intensity".into(), serde_json::json!(self.neon_intensity));
        cfg.insert("animate_bg".into(), serde_json::json!(self.animate_bg));
        // Legacy
        cfg.insert("cor_sidebar".into(), serde_json::json!(self.sidebar.to_hex()));
        cfg.insert("cor_painel".into(), serde_json::json!(self.painel.to_hex()));
        cfg.insert("cor_card".into(), serde_json::json!(self.card.to_hex()));
        cfg.insert("cor_vermelho".into(), serde_json::json!(self.vermelho.to_hex()));
        cfg.insert("cor_creme".into(), serde_json::json!(self.creme.to_hex()));
        cfg.insert("cor_texto_sec".into(), serde_json::json!(self.texto_sec.to_hex()));
        salvar_ui_config(&cfg);
    }
}

fn cor(cfg: &serde_json::Map<String, serde_json::Value>, chave: &str, padrao: u32) -> egui::Color32 {
    if let Some(h) = get_str(cfg, chave).strip_prefix('#') {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            // Aceita tanto #RRGGBB (formato novo) quanto #RRGGBBAA (legado do app Python).
            return if h.len() == 8 {
                egui::Color32::from_rgb(
                    ((v >> 24) & 0xFF) as u8,
                    ((v >> 16) & 0xFF) as u8,
                    ((v >> 8) & 0xFF) as u8,
                )
            } else {
                egui::Color32::from_rgb(
                    ((v >> 16) & 0xFF) as u8,
                    ((v >> 8) & 0xFF) as u8,
                    (v & 0xFF) as u8,
                )
            };
        }
    }
    egui::Color32::from_rgb(
        ((padrao >> 16) & 0xFF) as u8,
        ((padrao >> 8) & 0xFF) as u8,
        (padrao & 0xFF) as u8,
    )
}

trait ToHex {
    fn to_hex(&self) -> String;
}
impl ToHex for egui::Color32 {
    fn to_hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r(), self.g(), self.b())
    }
}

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
    titulos_cache: Option<Vec<String>>,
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
    stats: (i64, i64),
    
    janela_kindle: bool,
    janela_ui: bool,
    janela_erro: Option<String>,
    janela_ok: Option<String>,
    repo_github: String,
    verificando_update: bool,
    update_disponivel: Option<updater::Release>,
    janela_confirmar: Option<(String, Box<dyn FnOnce(&mut Self) + Send>)>,
    janela_kindle_envio: Option<(CardObra, Option<PathBuf>)>,
    pendente_kindle_envio: Option<(CardObra, PathBuf)>,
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
            update_disponivel: None,
            janela_confirmar: None,
            janela_kindle_envio: None,
            pendente_kindle_envio: None,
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
        };
        
        app.pedir_autores();
        app.carregar_config_kindle();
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
        
        if !busca.is_empty() || titulo_filtro.is_some() {
            let termo = if !busca.is_empty() { busca } else { titulo_filtro.unwrap() };
            self.spawn(move |tx| {
                let params: Vec<&dyn rusqlite::ToSql> = vec![&termo];
                let mut rows = db::consultar(
                    "SELECT id, autor, titulo, ano, url, capa_url FROM obras WHERE titulo LIKE ?1",
                    &params,
                ).unwrap_or_default();
                rows.retain(|o| crate::text::casa_busca(&termo, &o.titulo));
                let mut obras = deduplicar_obras(rows, None);
                ordenar_obras(&mut obras);
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
            return;
        }
        
        if let Some(autor) = autor {
            let dict = dict.clone();
            self.spawn(move |tx| {
                let obras = db::obras_do_autor(&autor, &dict, ano.as_deref(), titulo_filtro.as_deref());
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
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
    
    fn autocomplete(&mut self, _ui: &egui::Ui, resp: &egui::Response, tipo: Sugestao) {
        let (texto, _id, fonte): (String, &str, Vec<String>) = match tipo {
            Sugestao::Autor => (
                self.filtro_autor.clone(),
                "sugestao_autor",
                self.autores.keys().cloned().collect(),
            ),
            Sugestao::Titulo => {
                if self.titulos_cache.is_none() {
                    let mut titulos: Vec<String> = db::consultar(
                        "SELECT id, autor, titulo, ano, url, capa_url FROM obras ORDER BY titulo",
                        &[],
                    ).unwrap_or_default().into_iter().map(|o| o.titulo).collect();
                    titulos.sort();
                    titulos.dedup();
                    self.titulos_cache = Some(titulos);
                }
                (
                    self.filtro_titulo.clone(),
                    "sugestao_titulo",
                    self.titulos_cache.clone().unwrap_or_default(),
                )
            }
        };
        let q = texto.trim().to_lowercase();
        let manter = resp.has_focus()
            || (self.sugestao_aberta.contains(&tipo) && self.sugestao_hover == Some(tipo));
        if q.len() < 2 || !manter {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
            return;
        }
        self.sugestao_aberta.insert(tipo);
        let matches: Vec<String> = fonte.into_iter()
            .filter(|s| s.to_lowercase().contains(&q))
            .take(8)
            .collect();
        if matches.is_empty() { return; }
        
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
                        for nome in matches {
                            let resp_item = ui.selectable_label(false, 
                                egui::RichText::new(&nome).size(13.0).color(self.tema.text_primary)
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
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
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
    
    fn converter_local(&mut self, _idx: usize) {}
    fn excluir_obra(&mut self, _idx: usize, _fmt: String) {}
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
        if self.k_kindle_email.trim().is_empty()
            || self.k_smtp_email.trim().is_empty()
            || self.k_smtp_senha.is_empty()
            || self.k_servidor.trim().is_empty()
        {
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
    fn disparar_envio_email(&self, _to: &str, _from: &str, _senha: &str, _servidor: &str, _porta: u16, _anexo: &PathBuf) {}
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
    fn alternar_sync(&mut self) {}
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

    fn buscar_atualizacoes(&mut self) {
        if self.verificando_update {
            return;
        }
        self.verificando_update = true;
        self.subtitulo = "Verificando atualizações…".into();
        let repo = self.repo_github.clone();
        self.spawn(move |tx| match updater::buscar(&repo) {
            Ok(r) => { let _ = tx.send(Msg::UpdateResultado(r)); }
            Err(e) => { let _ = tx.send(Msg::UpdateErro(e)); }
        });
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
    
    v.selection.bg_fill = tema.neon_cyan.gamma_multiply(0.15);
    v.selection.stroke.color = tema.neon_cyan;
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
        (egui::TextStyle::Heading, egui::FontId::new(28.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Body, egui::FontId::new(14.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Monospace, egui::FontId::new(13.0, egui::FontFamily::Monospace)),
        (egui::TextStyle::Button, egui::FontId::new(14.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Small, egui::FontId::new(11.0, egui::FontFamily::Proportional)),
    ].into();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 10.0);
    style.spacing.combo_width = 180.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

// ------------------------------------------------------------------ NEON BACKGROUND RENDERING
impl MiaApp {
    fn draw_neon_background(&mut self, ctx: &egui::Context, rect: egui::Rect, dt: f32) {
        if !self.tema.animate_bg { return; }
        
        self.bg_time += dt as f64;
        self.bg_grid_offset += dt * 10.0;
        if self.bg_grid_offset > 80.0 { self.bg_grid_offset = 0.0; }
        
        let painter = ctx.layer_painter(egui::LayerId::background());
        let intensity = self.tema.neon_intensity;
        
        // 1. Subtle grid
        let grid_color = self.tema.neon_cyan.gamma_multiply(0.02 * intensity);
        let spacing = 80.0;
        let offset = self.bg_grid_offset;
        let w = rect.width();
        let h = rect.height();
        
        for i in 0..=(w / spacing) as i32 + 1 {
            let x = rect.left() + i as f32 * spacing - offset;
            painter.line_segment([
                egui::pos2(x, rect.top()),
                egui::pos2(x, rect.bottom()),
            ], egui::Stroke::new(0.5, grid_color));
        }
        for i in 0..=(h / spacing) as i32 + 1 {
            let y = rect.top() + i as f32 * spacing - offset;
            painter.line_segment([
                egui::pos2(rect.left(), y),
                egui::pos2(rect.right(), y),
            ], egui::Stroke::new(0.5, grid_color));
        }
        
        // 2. Animated neon lines
        for line in &mut self.bg_lines {
            line.x += line.angle.cos() * line.speed * dt * 30.0;
            line.y += line.angle.sin() * line.speed * dt * 30.0;
            
            // Wrap around
            if line.x < rect.left() - 200.0 { line.x = rect.right() + 200.0; }
            if line.x > rect.right() + 200.0 { line.x = rect.left() - 200.0; }
            if line.y < rect.top() - 200.0 { line.y = rect.bottom() + 200.0; }
            if line.y > rect.bottom() + 200.0 { line.y = rect.top() - 200.0; }
            
            let end_x = line.x + line.angle.cos() * line.length;
            let end_y = line.y + line.angle.sin() * line.length;
            
            // Pulsing alpha
            let pulse = (self.bg_time * 2.0 + line.x as f64 * 0.01).sin() * 0.5 + 0.5;
            let alpha = (line.alpha * pulse as f32 * intensity) as f32;
            let color = line.color.gamma_multiply(alpha);
            
            // Main line with glow
            painter.line_segment([
                egui::pos2(line.x, line.y),
                egui::pos2(end_x, end_y),
            ], egui::Stroke::new(2.0, color));
            
            // Outer glow
            painter.line_segment([
                egui::pos2(line.x, line.y),
                egui::pos2(end_x, end_y),
            ], egui::Stroke::new(6.0, color.gamma_multiply(0.3)));
        }
        
        // 3. Corner accent glows (UNI FAN style)
        let corners = [
            (rect.left_top(), egui::Align2::LEFT_TOP),
            (rect.right_top(), egui::Align2::RIGHT_TOP),
            (rect.left_bottom(), egui::Align2::LEFT_BOTTOM),
            (rect.right_bottom(), egui::Align2::RIGHT_BOTTOM),
        ];
        
        for (pos, _align) in corners {
            let pulse = (self.bg_time * 1.5).sin() * 0.5 + 0.5;
            let r = 120.0 * intensity * pulse as f32;
            painter.circle_filled(pos, r, self.tema.neon_cyan.gamma_multiply(0.015 * intensity * pulse as f32));
            painter.circle_stroke(pos, r, egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.05 * intensity)));
            
            let r2 = 60.0 * intensity * pulse as f32;
            painter.circle_filled(pos, r2, self.tema.neon_magenta.gamma_multiply(0.01 * intensity * pulse as f32));
        }
        
        // 4. Center subtle pulse
        let center_pulse = (self.bg_time * 0.8).sin() * 0.5 + 0.5;
        let center = rect.center();
        let cr = 200.0 * intensity * center_pulse as f32;
        painter.circle_filled(center, cr, self.tema.neon_amber.gamma_multiply(0.003 * intensity));
    }
}

// ------------------------------------------------------------------ UI COMPONENTS
impl MiaApp {
    fn neon_card_frame(&self, hover: bool, selected: bool) -> egui::Frame {
        let mut frame = egui::Frame::NONE
            .fill(self.tema.bg_elevated)
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(0))
            .shadow(egui::epaint::Shadow {
                color: self.tema.neon_cyan.gamma_multiply(if hover { 0.12 } else { 0.05 }),
                offset: [0, if hover { 8 } else { 4 }],
                blur: if hover { 24 } else { 16 },
                spread: 0,
            });
        
        if hover {
            frame = frame.stroke(egui::Stroke::new(1.5, self.tema.neon_cyan.gamma_multiply(0.6)));
        } else if selected {
            frame = frame.stroke(egui::Stroke::new(1.0, self.tema.neon_magenta.gamma_multiply(0.5)));
        } else {
            frame = frame.stroke(egui::Stroke::new(1.0, self.tema.bg_glass));
        }
        frame
    }
    
    fn neon_button(&self, text: &str, primary: bool, small: bool) -> egui::Button {
        let btn = egui::Button::new(
            egui::RichText::new(text)
                .size(if small { 12.0 } else { 13.0 })
                .strong()
                .color(if primary { self.tema.bg_deep } else { self.tema.text_primary })
        )
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(if small { 80.0 } else { 100.0 }, if small { 32.0 } else { 38.0 }));
        
        if primary {
            btn.fill(self.tema.neon_cyan)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan))
        } else {
            btn.fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.4)))
        }
    }
    
    fn card_ui(&mut self, ui: &mut egui::Ui, idx: usize, card_w: f32) {
        let obra = match self.obras.get(idx) { Some(o) => o.clone(), None => return };
        self.pedir_capa(&obra);
        let chave = format!("{}|{}|{}", obra.autor, obra.ano, obra.titulo);
        let fmt_atual = obra.fmt.clone().unwrap_or_else(|| self.formato.clone());

        let tem_kindle = self.arquivo_para_kindle(&obra).is_some();
        let capa_h = card_w * (covers::CAPA_H as f32 / covers::CAPA_W as f32);
        let bar_h = if tem_kindle { 44.0 } else { 0.0 };
        let card_h = capa_h + bar_h;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
        let hover = resp.hovered();
        let frame = self.neon_card_frame(hover, false);
        let mut card_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        #[derive(Clone)]
        enum AcaoCard {
            Formato(String, bool),
            Kindle,
        }
        let mut acao: Option<AcaoCard> = None;

        frame.show(&mut card_ui, |ui| {
            ui.set_min_size(egui::vec2(card_w, card_h));
            ui.set_max_size(egui::vec2(card_w, card_h));
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            // ---- CAPA ----
            let (capa_rect, capa_resp) = ui.allocate_exact_size(
                egui::vec2(card_w, capa_h),
                egui::Sense::click(),
            );

            if let Some(tex) = self.capas.get(&chave) {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), capa_rect, uv, egui::Color32::WHITE);
            } else {
                // Enquanto a capa é gerada: título no centro, autor/ano nos cantos
                ui.painter().rect_filled(capa_rect, 0.0, self.tema.bg_base);
                let titulo_curto = if obra.titulo.chars().count() > 46 {
                    format!("{}…", obra.titulo.chars().take(43).collect::<String>())
                } else {
                    obra.titulo.clone()
                };
                ui.painter().text(
                    capa_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &titulo_curto,
                    egui::FontId::proportional((card_w * 0.055).clamp(11.0, 18.0)),
                    self.tema.text_primary,
                );
                ui.painter().text(
                    egui::pos2(capa_rect.left() + 10.0, capa_rect.bottom() - 10.0),
                    egui::Align2::LEFT_BOTTOM,
                    &obra.autor,
                    egui::FontId::proportional(10.0),
                    self.tema.text_secondary,
                );
                ui.painter().text(
                    egui::pos2(capa_rect.right() - 10.0, capa_rect.bottom() - 10.0),
                    egui::Align2::RIGHT_BOTTOM,
                    &obra.ano,
                    egui::FontId::proportional(10.0),
                    self.tema.text_secondary,
                );
                if self.capas_pedidas.contains(&chave) {
                    ui.painter().text(
                        egui::pos2(capa_rect.center().x, capa_rect.top() + 12.0),
                        egui::Align2::CENTER_TOP,
                        "gerando capa…",
                        egui::FontId::proportional(9.0),
                        self.tema.text_dim,
                    );
                }
            }

            // Hover: apenas o cursor indica que a capa é clicável
            if capa_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            // Badge do formato atual (canto superior direito)
            let badge_rect = egui::Rect::from_min_size(
                capa_rect.right_top() + egui::vec2(-12.0, 12.0) - egui::vec2(56.0, 0.0),
                egui::vec2(56.0, 24.0),
            );
            ui.painter().rect_filled(badge_rect, 8.0, self.tema.neon_cyan.gamma_multiply(0.9));
            ui.painter().text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                &fmt_atual,
                egui::FontId::new(9.0, egui::FontFamily::Proportional),
                self.tema.bg_deep,
            );

            if capa_resp.clicked() {
                let existe = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, &fmt_atual).exists();
                acao = Some(AcaoCard::Formato(fmt_atual.clone(), existe));
            }

            // ---- BARRA INFERIOR (somente baixados): enviar para o Kindle ----
            if tem_kindle {
                let (bar_rect, _) = ui.allocate_exact_size(
                    egui::vec2(card_w, bar_h),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(bar_rect, 0.0, self.tema.bg_base);
                ui.painter().hline(
                    bar_rect.left()..=bar_rect.right(),
                    bar_rect.top(),
                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.22)),
                );

                let btn_k = bar_rect.shrink2(egui::vec2(8.0, 6.0));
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
                let fundo = if resp_k.hovered() {
                    egui::Color32::from_rgb(0x2A, 0x3B, 0x52)
                } else {
                    egui::Color32::from_rgb(0x1B, 0x24, 0x31)
                };
                p.rect_filled(btn_k, 6.0, fundo);
                p.rect_stroke(
                    btn_k,
                    6.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4A, 0x5A, 0x74)),
                    egui::StrokeKind::Inside,
                );
                // Ícone de leitor Kindle
                let dev = egui::Rect::from_center_size(
                    egui::pos2(btn_k.left() + 20.0, btn_k.center().y),
                    egui::vec2(15.0, 21.0),
                );
                p.rect_filled(dev, 2.5, egui::Color32::from_rgb(0xE6, 0xE6, 0xE6));
                p.rect_filled(
                    dev.shrink2(egui::vec2(2.0, 3.5)),
                    1.0,
                    egui::Color32::from_rgb(0x9A, 0x9A, 0xA5),
                );
                // Wordmark "kindle"
                p.text(
                    egui::pos2(btn_k.left() + 34.0, btn_k.center().y),
                    egui::Align2::LEFT_CENTER,
                    "kindle",
                    egui::FontId::new(15.0, egui::FontFamily::Proportional),
                    egui::Color32::from_rgb(0xE8, 0xEA, 0xED),
                );
                p.text(
                    egui::pos2(btn_k.right() - 10.0, btn_k.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "enviar →",
                    egui::FontId::proportional(9.5),
                    egui::Color32::from_rgb(0xFF, 0xB8, 0x00),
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
            Some(AcaoCard::Kindle) => self.enviar_kindle(idx),
            None => {}
        }
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        // Error modal
        if let Some(msg) = self.janela_erro.clone() {
            let mut open = true;
            egui::Window::new("⚠")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_magenta))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_magenta.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("⚠").size(40.0).color(self.tema.neon_magenta));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(&msg).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 40.0))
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
            egui::Window::new("✅")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_green))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_green.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("✅").size(40.0).color(self.tema.neon_green));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(&msg).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 40.0))
                        ).clicked() {
                            self.janela_ok = None;
                        }
                    });
                });
            if !open { self.janela_ok = None; }
        }
        
        // Confirmation modal
        if let Some((texto, acao)) = self.janela_confirmar.take() {
            let mut open = true;
            let mut confirmado = false;
            let mut cancelado = false;
            egui::Window::new("Confirmar")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_amber))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_amber.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(&texto).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(
                                    self.neon_button("Cancelar", false, false)
                                ).clicked() {
                                    cancelado = true;
                                }
                                ui.add_space(12.0);
                                if ui.add(
                                    self.neon_button("Confirmar", true, false)
                                ).clicked() {
                                    confirmado = true;
                                }
                            });
                        });
                    });
                });
            if confirmado {
                acao(self);
            } else if open && !cancelado {
                self.janela_confirmar = Some((texto, acao));
            }
        }
        
        // Kindle config
        if self.janela_kindle {
            let mut open = true;
            egui::Window::new("📧  Kindle")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.5)))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("ENVIAR PARA KINDLE").size(20.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(
                            "1) Amazon > Conteúdo e dispositivos > Preferências > Documentos pessoais
                             Adicione seu e-mail @kindle.com e autorize seu e-mail de envio.
                             2) Use SENHA DE APP (não a senha normal).
                             3) USB: app copia direto se Kindle conectado."
                        ).size(12.0).color(self.tema.text_secondary));
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        let campo = |ui: &mut egui::Ui, rotulo: &str, texto: &mut String, senha: bool| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(rotulo).size(12.0).color(self.tema.text_secondary));
                                ui.add_space(8.0);
                                let fonte = egui::FontId::proportional(14.0);
                                if senha {
                                    ui.add(egui::TextEdit::singleline(texto).password(true).font(fonte).desired_width(f32::INFINITY)
                                        );
                                } else {
                                    ui.add(egui::TextEdit::singleline(texto).font(fonte).desired_width(f32::INFINITY)
                                        );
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
            if !open { self.janela_kindle = false; }
        }
        
        // UI Config
        if self.janela_ui {
            let mut open = true;
            egui::Window::new("⚙️  Configurações")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .vscroll(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.5)))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("TEMA UJR").size(20.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(16.0);
                        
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
                        ui.label(
                            egui::RichText::new(format!("Versão atual: {}", updater::versao_atual()))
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
                            self.buscar_atualizacoes();
                        }
                        if let Some(r) = self.update_disponivel.clone() {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(format!("Nova versão disponível: {}", r.tag))
                                    .size(12.0)
                                    .strong()
                                    .color(self.tema.neon_magenta),
                            );
                            if ui.add(self.neon_button("Abrir página da release", false, false)).clicked() {
                                let _ = open::that(&r.url);
                            }
                        }
                        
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
                                    salvar_ui_config(&cfg);
                                    aplicar_visuals(ctx, &self.tema);
                                    self.janela_ui = false;
                                }
                            });
                        });
                    });
                });
            if !open { self.janela_ui = false; }
        }
    }
}

// ------------------------------------------------------------------ MAIN UI
impl eframe::App for MiaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Animation time
        let dt = ctx.input(|i| i.stable_dt);
        self.draw_neon_background(&ctx, ctx.viewport_rect(), dt);
        
        // Drain messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Autores(a) => {
                    self.autores = a;
                    self.autores_carregando = false;
                    self.pedir_obras_catalogo();
                }
                Msg::Obras(o) => {
                    self.obras = o;
                    self.pagina = 0;
                    self.pedir_capas_pagina();
                }
                Msg::Anos(a) => {
                    self.anos_autor = a;
                    if !self.filtro_ano.is_empty() && self.filtro_ano != "Todos os Anos" && !self.anos_autor.contains(&self.filtro_ano) {
                        self.filtro_ano.clear();
                        self.pedir_obras_catalogo();
                    }
                }
                Msg::DownloadOk { .. } => {
                    self.atividade = None;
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
                Msg::SyncProgresso(s) => { self.subtitulo = s; }
                Msg::SyncFim(n, t, e) => {
                    self.sync_pendente = None;
                    self.sync_fim_pendente = true;
                    self.stats = (n as i64, t as i64);
                    self.atualizar_view();
                }
                Msg::AtivInicio { texto } => { self.atividade = Some((texto, -1.0)); }
                Msg::AtivProgresso { texto, frac } => { self.atividade = Some((texto, frac)); }
                Msg::AtivFim => { self.atividade = None; }
                Msg::Ok(s) => { self.atividade = None; self.janela_ok = Some(s); }
                Msg::Falha(e) => { self.janela_erro = Some(e); }
                Msg::UpdateResultado(r) => {
                    self.verificando_update = false;
                    if updater::mais_nova(&r.tag, updater::versao_atual()) {
                        self.subtitulo = format!("Atualização disponível: {}", r.tag);
                        self.update_disponivel = Some(r);
                    } else {
                        self.subtitulo = format!("Versão {} (mais recente)", updater::versao_atual());
                        self.janela_ok = Some(format!(
                            "Você já está na versão mais recente ({}).",
                            updater::versao_atual()
                        ));
                    }
                }
                Msg::UpdateErro(e) => {
                    self.verificando_update = false;
                    self.janela_erro = Some(e);
                }
            }
        }
        
        // Deep background
        ctx.layer_painter(egui::LayerId::background()).rect_filled(ctx.viewport_rect(), 0.0, self.tema.bg_deep);
        
        // ===== TOP BAR =====
        egui::Panel::top("top_bar")
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.15)))
                .inner_margin(egui::Margin::symmetric(24, 14))
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Logo
                    ui.label(egui::RichText::new("MIA").size(28.0).strong().color(self.tema.neon_cyan));
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Arquivo Revolucionário").size(12.0).color(self.tema.text_muted));
                    
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Stats
                        if self.stats.1 > 0 {
                            ui.label(egui::RichText::new(format!("{} / {} obras", self.stats.0, self.stats.1)).size(11.0).color(self.tema.text_dim));
                            ui.add_space(16.0);
                        }
                        
                        // Activity bar
                        if let Some((texto, frac)) = self.atividade.clone() {
                            ui.add_space(16.0);
                            let w = 280.0;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&texto).size(11.0).color(self.tema.text_secondary));
                                if frac < 0.0 {
                                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    let t = (ctx.input(|i| i.time) * 2.5).sin() * 0.5 + 0.5;
                                    let seg = (w * 0.35).clamp(50.0, 140.0);
                                    let x0 = rect.left() + t as f32 * (w - seg);
                                    // Neon progress bar
                                    p.rect_filled(
                                        egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x0 + seg, rect.bottom())),
                                        3.0,
                                        self.tema.neon_cyan,
                                    );
                                    p.rect_filled(
                                        egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x0 + seg, rect.bottom())),
                                        3.0,
                                        self.tema.neon_cyan.gamma_multiply(0.3),
                                    );
                                } else {
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(w)
                                            .desired_height(6.0)
                                            .text(format!("{:.0}%", frac * 100.0))
                                            .fill(self.tema.neon_cyan)
                                            ,
                                    );
                                }
                            });
                        }
                    });
                });
            });
        
        // ===== SEARCH BAR (Catalog only) =====
        if matches!(self.aba, Aba::Catalogo) {
            egui::Panel::top("search_bar")
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_deep)
                    .inner_margin(egui::Margin::symmetric(24, 10))
                )
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .fill(self.tema.bg_elevated)
                        .corner_radius(egui::CornerRadius::same(14))
                        .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.3)))
                        .inner_margin(egui::Margin::symmetric(18, 14))
                        .shadow(egui::epaint::Shadow {
                            color: self.tema.neon_cyan.gamma_multiply(0.1),
                            offset: [0, 4],
                            blur: 20,
                            spread: 0,
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("🔍").size(18.0).color(self.tema.text_muted));
                                
                                let resp = ui.add(
                                    egui::TextEdit::singleline(&mut self.busca_global)
                                        .hint_text("Buscar autor, título, ano…")
                                        .font(egui::FontId::proportional(15.0))
                                        .desired_width(f32::INFINITY)
                                        
                                );
                                
                                if !self.busca_global.is_empty() {
                                    if ui.add(
                                        egui::Button::new("✕")
                                            .fill(egui::Color32::TRANSPARENT)
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .min_size(egui::vec2(32.0, 32.0))
                                    ).clicked() {
                                        self.busca_global.clear();
                                        self.atualizar_view();
                                    }
                                }
                                
                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(12.0);
                                
                                if !self.filtro_autor.is_empty() || !self.filtro_ano.is_empty() || !self.filtro_titulo.is_empty() || self.autor_selecionado.is_some() {
                                    if ui.add(
                                        egui::Button::new(egui::RichText::new("🗑 Limpar").size(12.0).color(self.tema.text_secondary))
                                            .fill(egui::Color32::TRANSPARENT)
                                            .corner_radius(egui::CornerRadius::same(8))
                                    ).clicked() {
                                        self.filtro_autor.clear();
                                        self.filtro_ano.clear();
                                        self.filtro_titulo.clear();
                                        self.busca_global.clear();
                                        self.anos_autor.clear();
                                        self.autor_selecionado = None;
                                        self.atualizar_view();
                                    }
                                }
                            });
                        });
                });
        }
        
        // ===== SIDEBAR =====
        egui::Panel::left("sidebar")
            .exact_size(240.0)
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.1)))
                .inner_margin(egui::Margin::symmetric(16, 20))
            )
            .show(ui, |ui| {
                // Logo
                ui.vertical_centered(|ui| {
                    ui.add_space(12.0);
                    ui.label(egui::RichText::new("MIA").size(32.0).strong().color(self.tema.neon_cyan));
                    ui.label(egui::RichText::new("Biblioteca").size(11.0).color(self.tema.text_dim));
                    ui.add_space(20.0);
                    
                    // Neon divider
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
                    ui.painter().hline(
                        rect.left() + 20.0..=rect.right() - 20.0,
                        rect.center().y,
                        egui::Stroke::new(2.0, self.tema.neon_cyan),
                    );
                    ui.add_space(20.0);
                });
                
                // Nav
                let nav_items = [
                    (Aba::Catalogo, "📚", "Catálogo", "Buscar e baixar obras"),
                    (Aba::Downloads, "📁", "Downloads", "Arquivos locais"),
                ];
                
                for (aba, icone, titulo, desc) in nav_items {
                    let ativo = self.aba == aba;
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(format!("{}  {}", icone, titulo))
                                .size(14.0)
                                .color(if ativo { self.tema.bg_deep } else { self.tema.text_secondary })
                                .strong()
                        )
                        .fill(if ativo { self.tema.neon_cyan } else { egui::Color32::TRANSPARENT })
                        .stroke(if ativo { egui::Stroke::NONE } else { egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.3)) })
                        .corner_radius(egui::CornerRadius::same(10))
                        .min_size(egui::vec2(ui.available_width(), 42.0))
                        .wrap()
                    );
                    if resp.hovered() && !ativo {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        self.aba = aba;
                        self.atualizar_view();
                    }
                    if resp.hovered() {
                        resp.on_hover_text(desc);
                    }
                    ui.add_space(6.0);
                }
                
                ui.add_space(18.0);

                // Formato global de download
                ui.label(egui::RichText::new("FORMATO DE DOWNLOAD").size(10.0).strong().color(self.tema.text_dim));
                ui.add_space(8.0);
                let mut sel = self.formato.clone();
                egui::ComboBox::from_id_salt("fmt_sidebar")
                    .selected_text(egui::RichText::new(&sel).size(13.0).strong().color(self.tema.neon_cyan))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for f in crate::converter::FORMATOS {
                            ui.selectable_value(&mut sel, f.to_string(), f);
                        }
                    });
                if sel != self.formato {
                    self.mudar_formato(&sel);
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Os próximos downloads usarão este formato.")
                        .size(9.5)
                        .color(self.tema.text_dim),
                );

                ui.add_space(24.0);
                
                // Divider
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
                ui.painter().hline(
                    rect.left()..=rect.right(),
                    rect.center().y,
                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.2)),
                );
                ui.add_space(16.0);
                
                // Actions
                ui.label(egui::RichText::new("AÇÕES").size(10.0).strong().color(self.tema.text_dim));
                ui.add_space(10.0);
                
                let actions = [
                    ("🔄", "Sincronizar", self.sync_pendente.is_some()),
                    ("📧", "Kindle", false),
                    ("⚙️", "Configurações", false),
                ];
                
                for (icone, label, _loading) in actions {
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(format!("{}  {}", icone, label))
                                .size(13.0)
                                .color(self.tema.text_secondary)
                        )
                        .fill(egui::Color32::TRANSPARENT)
                        .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.3)))
                        .corner_radius(egui::CornerRadius::same(8))
                        .min_size(egui::vec2(ui.available_width(), 36.0))
                    );
                    if resp.clicked() {
                        match label {
                            "Sincronizar" => self.alternar_sync(),
                            "Kindle" => self.abrir_config_kindle(),
                            "Configurações" => self.janela_ui = true,
                            _ => {}
                        }
                    }
                    ui.add_space(4.0);
                }
                
                if let Some(_) = &self.sync_pendente {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new("Sincronizando...").size(11.0).color(self.tema.neon_cyan));
                    });
                }
            });
        
        // ===== CENTRAL PANEL =====
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(self.tema.bg_deep))
            .show(ui, |ui| {
                // Controls panel (Catalog only)
                if matches!(self.aba, Aba::Catalogo) {
                    egui::Frame::NONE
                        .fill(self.tema.bg_elevated)
                        .corner_radius(egui::CornerRadius::same(12))
                        .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.2)))
                        .inner_margin(egui::Margin::symmetric(20, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Autor filter
                                let resp_autor = ui.add(
                                    egui::TextEdit::singleline(&mut self.filtro_autor)
                                        .hint_text("Filtrar autor…")
                                        .desired_width(180.0)
                                        .font(egui::FontId::proportional(14.0))
                                        
                                );
                                if ui.add(self.neon_button("Filtrar", false, true)).clicked() {
                                    self.filtrar_autor();
                                }
                                self.autocomplete(ui, &resp_autor, Sugestao::Autor);
                                
                                ui.add_space(16.0);
                                ui.separator();
                                ui.add_space(16.0);
                                
                                // Year dropdown
                                let rotulo_ano = if self.filtro_ano.is_empty() { "Todos os Anos".to_string() } else { self.filtro_ano.clone() };
                                egui::ComboBox::from_id_salt("filtro_ano")
                                    .selected_text(&rotulo_ano)
                                    .width(130.0)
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
                                
                                ui.add_space(16.0);
                                ui.separator();
                                ui.add_space(16.0);
                                
                                // Title filter
                                let resp_titulo = ui.add(
                                    egui::TextEdit::singleline(&mut self.filtro_titulo)
                                        .hint_text("Filtrar título…")
                                        .desired_width(220.0)
                                        .font(egui::FontId::proportional(14.0))
                                        
                                );
                                if ui.add(self.neon_button("Buscar", true, true)).clicked() {
                                    self.pedir_obras_catalogo();
                                }
                                self.autocomplete(ui, &resp_titulo, Sugestao::Titulo);
                            });
                        });
                    ui.add_space(16.0);
                } else {
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new(format!("Arquivos em {}", paths::pasta_docs().display())).size(12.0).color(self.tema.text_muted));
                    ui.add_space(16.0);
                }
                
                // Pagination
                if !self.obras.is_empty() {
                    let total_paginas = self.obras.len().div_ceil(POR_PAGINA).max(1);
                    self.pagina = self.pagina.min(total_paginas - 1);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(format!("{} obras · p. {} / {}", self.obras.len(), self.pagina + 1, total_paginas)).size(11.0).color(self.tema.text_dim));
                        ui.separator();
                        let window = 3;
                        let start = self.pagina.saturating_sub(window);
                        let end = (self.pagina + window + 1).min(total_paginas);
                        let mut pages: Vec<usize> = (start..end).collect();
                        if start > 0 { pages.insert(0, 0); pages.insert(1, usize::MAX); }
                        if end < total_paginas { pages.push(usize::MAX); pages.push(total_paginas - 1); }
                        for p in pages {
                            if p == usize::MAX {
                                ui.label(egui::RichText::new("…").color(self.tema.text_dim));
                            } else {
                                let active = p == self.pagina;
                                let label = (p + 1).to_string();
                                let btn = if active {
                                    self.neon_button(&label, true, true)
                                } else {
                                    self.neon_button(&label, false, true)
                                };
                                if ui.add(btn.min_size(egui::vec2(32.0, 32.0))).clicked() && !active {
                                    self.pagina = p;
                                    self.pedir_capas_pagina();
                                }
                            }
                        }
                    });
                    ui.add_space(12.0);
                }
                
                // Grid
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        let gap = 18.0;
                        let margin = 60.0;
                        let avail = (ui.available_width() - margin).max(200.0);
                        let target = 280.0;
                        let cols = (avail / (target + gap)).floor().max(1.0) as usize;
                        let card_w = (avail - (cols - 1) as f32 * gap) / cols as f32;
                        
                        let start = self.pagina * POR_PAGINA;
                        let end = (start + POR_PAGINA).min(self.obras.len());
                        let mut first_row = true;
                        let mut idx = start;
                        
                        while idx < end {
                            if !first_row {
                                // Subtle shelf divider
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 4.0), egui::Sense::hover());
                                ui.painter().hline(
                                    rect.left() + 10.0..=rect.right() - 10.0,
                                    rect.center().y,
                                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.15)),
                                );
                                ui.add_space(10.0);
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
                            ui.add_space(100.0);
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    ui.label(egui::RichText::new("📭").size(64.0).color(self.tema.text_dim));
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
    }
}

// ------------------------------------------------------------------ MAIN
fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1400.0, 900.0])
            .with_min_inner_size([1000.0, 700.0])
            .with_title("MIA — Biblioteca Neon"),
        ..Default::default()
    };
    eframe::run_native("MIA", options, Box::new(|cc| Ok(Box::new(MiaApp::new(cc)))))
}






