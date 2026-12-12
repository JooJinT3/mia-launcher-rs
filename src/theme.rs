//! Tema visual (paleta, configuração e persistência).
use crate::config::*;
use eframe::egui;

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
