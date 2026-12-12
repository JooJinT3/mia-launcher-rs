//! config.json / ui_config.json — mesmas chaves do app Python.
use serde_json::{Map, Value};
use std::path::Path;

fn ler_json(caminho: &Path) -> Map<String, Value> {
    std::fs::read_to_string(caminho)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default()
}

fn gravar_json(caminho: &Path, cfg: &Map<String, Value>) {
    if let Ok(s) = serde_json::to_string_pretty(cfg) {
        let _ = std::fs::write(caminho, s);
    }
}

pub fn carregar_config() -> Map<String, Value> {
    let mut cfg = ler_json(&crate::paths::config_path());
    // Versões antigas podiam ter 'smtp_senha' em texto puro: remove do arquivo
    // (a migração para o cofre é feita pela camada de credenciais na UI).
    if cfg.remove("smtp_senha").is_some() {
        gravar_json(&crate::paths::config_path(), &cfg);
    }
    cfg
}

pub fn salvar_config(cfg: &Map<String, Value>) {
    let mut limpo = cfg.clone();
    limpo.remove("smtp_senha"); // a senha nunca vai para o arquivo
    gravar_json(&crate::paths::config_path(), &limpo);
}

pub fn carregar_ui_config() -> Map<String, Value> {
    ler_json(&crate::paths::ui_config_path())
}

pub fn salvar_ui_config(cfg: &Map<String, Value>) {
    gravar_json(&crate::paths::ui_config_path(), cfg);
}

pub fn get_str(cfg: &Map<String, Value>, chave: &str) -> String {
    cfg.get(chave).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

pub fn get_usize(cfg: &Map<String, Value>, chave: &str, padrao: usize) -> usize {
    cfg.get(chave).and_then(|v| v.as_u64()).map(|n| n as usize).unwrap_or(padrao)
}

pub fn get_f64(cfg: &Map<String, Value>, chave: &str, padrao: f64) -> f64 {
    cfg.get(chave).and_then(|v| v.as_f64()).unwrap_or(padrao)
}

pub fn get_bool(cfg: &Map<String, Value>, chave: &str, padrao: bool) -> bool {
    cfg.get(chave).and_then(|v| v.as_bool()).unwrap_or(padrao)
}
