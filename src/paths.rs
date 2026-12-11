use std::path::{Path, PathBuf};

/// Pasta de dados portátil: MIA-DADOS ao lado do executável.
/// MIA_DATA_DIR sobrescreve (útil em dev para apontar para a biblioteca_local do Python).
pub fn pasta_base() -> PathBuf {
    if let Ok(v) = std::env::var("MIA_DATA_DIR") {
        if !v.is_empty() {
            return PathBuf::from(v);
        }
    }
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."));
    exe_dir.join("MIA-DADOS")
}

/// Downloads: MIA-DOCS ao lado do executável (ou do fonte, em dev).
pub fn pasta_docs() -> PathBuf {
    let base = if let Ok(exe) = std::env::current_exe() {
        exe.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("."))
    } else {
        PathBuf::from(".")
    };
    base.join("MIA-DOCS")
}

pub fn pasta_capas() -> PathBuf {
    pasta_base().join("capas")
}

pub const FORMATOS: [&str; 4] = ["PDF", "EPUB", "DOCX", "DOC"];

/// Subpasta de cada formato dentro de MIA-DOCS (DOCX e DOC dividem "DOCS").
pub fn subpasta_formato(fmt: &str) -> &'static str {
    match fmt {
        "EPUB" => "EPUB",
        "DOCX" | "DOC" => "DOCS",
        _ => "PDF",
    }
}

pub fn pasta_formato(fmt: &str) -> PathBuf {
    pasta_docs().join(subpasta_formato(fmt))
}

pub fn db_path() -> PathBuf {
    pasta_base().join("mia_dados.db")
}

pub fn config_path() -> PathBuf {
    pasta_base().join("config.json")
}

pub fn ui_config_path() -> PathBuf {
    pasta_base().join("ui_config.json")
}

pub fn pdfs_verificados_path() -> PathBuf {
    pasta_base().join("pdfs_verificados.txt")
}

pub fn caminho_obra(autor: &str, ano: &str, titulo: &str, fmt: &str) -> PathBuf {
    pasta_formato(fmt).join(format!(
        "{} - {} - {}.{}",
        limpar_nome(autor),
        limpar_nome(ano),
        limpar_nome(titulo),
        fmt.to_lowercase()
    ))
}

pub fn caminho_capa_obra(autor: &str, ano: &str, titulo: &str) -> PathBuf {
    pasta_capas().join(format!(
        "{}_{}_{}.png",
        limpar_nome(autor),
        limpar_nome(ano),
        limpar_nome(titulo)
    ))
}

pub fn nome_base(autor: &str, ano: &str, titulo: &str) -> String {
    format!(
        "{} - {} - {}",
        limpar_nome(autor),
        limpar_nome(ano),
        limpar_nome(titulo)
    )
}

/// Remove caracteres inválidos em nome de arquivo do Windows.
pub fn limpar_nome(nome: &str) -> String {
    let limpo: String = nome
        .chars()
        .map(|c| match c {
            '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|' => ' ',
            _ => c,
        })
        .collect();
    let limpo = limpo.trim().to_string();
    if limpo.chars().count() > 80 {
        limpo.chars().take(80).collect::<String>().trim().to_string()
    } else {
        limpo
    }
}

pub fn arquivo_existe(caminho: &Path) -> bool {
    caminho.is_file()
}
