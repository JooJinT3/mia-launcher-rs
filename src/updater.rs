//! Verificação e download de atualizações pelo GitHub Releases.
//!
//! Consulta `https://api.github.com/repos/<owner>/<repo>/releases/latest`,
//! compara a tag com a versão compilada (`CARGO_PKG_VERSION`) e baixa o
//! `.exe` anexado à release para uma pasta ao lado do executável atual.
use crate::http;
use std::fs;
use std::path::{Path, PathBuf};

/// Repositório padrão — pode ser trocado em Configurações.
pub const REPO_PADRAO: &str = "JooJinT3/mia-launcher-rs";
/// Nome esperado do executável anexado em cada release.
pub const ARQUIVO_EXE: &str = "mia-launcher-rs.exe";

#[derive(Clone, Debug)]
pub struct Asset {
    pub nome: String,
    pub url: String,
    pub tamanho: u64,
}

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub notas: String,
    pub asset: Option<Asset>,
}

pub fn versao_atual() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Converte "v1.2.3" / "1.2.3-beta" em componentes numéricos comparáveis.
fn componentes(v: &str) -> Vec<u32> {
    let limpo = v.trim().trim_start_matches(['v', 'V']);
    limpo
        .split('.')
        .map(|p| {
            p.split(|c: char| !c.is_ascii_digit())
                .next()
                .unwrap_or("0")
                .parse()
                .unwrap_or(0)
        })
        .collect()
}

/// `true` se `remota` for mais nova que `atual` (comparação semver simples).
pub fn mais_nova(remota: &str, atual: &str) -> bool {
    let a = componentes(remota);
    let b = componentes(atual);
    for i in 0..3 {
        let x = *a.get(i).unwrap_or(&0);
        let y = *b.get(i).unwrap_or(&0);
        if x != y {
            return x > y;
        }
    }
    false
}

fn achar_asset(assets: &[serde_json::Value]) -> Option<Asset> {
    let mut primeiro = None;
    for a in assets {
        let nome = a.get("name").and_then(|n| n.as_str())?;
        if !nome.to_ascii_lowercase().ends_with(".exe") {
            continue;
        }
        let url = a
            .get("browser_download_url")
            .and_then(|u| u.as_str())?
            .to_string();
        let asset = Asset {
            nome: nome.to_string(),
            url,
            tamanho: a.get("size").and_then(|s| s.as_u64()).unwrap_or(0),
        };
        if nome.eq_ignore_ascii_case(ARQUIVO_EXE) {
            return Some(asset);
        }
        if primeiro.is_none() {
            primeiro = Some(asset);
        }
    }
    primeiro
}

/// Busca a última release publicada. Erros vêm com mensagem pronta para a UI.
pub fn buscar(repo: &str) -> Result<Release, String> {
    let repo = repo.trim().trim_matches('/');
    if repo.is_empty() || !repo.contains('/') {
        return Err("Configure o repositório GitHub no formato owner/repo (ex.: usuario/mia-launcher-rs).".into());
    }
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = http::get(&url, 15).map_err(|e| format!("Não foi possível consultar o GitHub: {e}"))?;
    if resp.status == 404 {
        return Err("Este repositório ainda não tem releases publicados (ou o nome está errado).".into());
    }
    if resp.status == 403 {
        return Err("O GitHub limitou as consultas (403). Tente novamente mais tarde.".into());
    }
    if resp.status != 200 {
        return Err(format!("O GitHub respondeu com erro {}.", resp.status));
    }
    let v: serde_json::Value =
        serde_json::from_slice(&resp.bytes).map_err(|e| format!("Resposta inválida do GitHub: {e}"))?;
    let tag = v.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let url = v.get("html_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
    let notas = v.get("body").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if tag.is_empty() {
        return Err("A release mais recente não tem tag de versão.".into());
    }
    let asset = v
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| achar_asset(arr));
    Ok(Release { tag, url, notas, asset })
}

/// Caminho do `.exe` baixado (ao lado do executável atual, para o rename ser atômico).
pub fn destino_atualizacao() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from(ARQUIVO_EXE));
    let nome = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| ARQUIVO_EXE.to_string());
    exe.with_file_name(format!("{nome}.new"))
}

/// Remove restos de atualizações anteriores em segundo plano.
///
/// Apenas o `.old` (executável antigo) é apagado. O `.new` NUNCA é removido
/// aqui: ele é a atualização baixada e `main.rs` tenta aplicá-lo na inicialização.
/// (A versão anterior desta função apagava o `.new` e corria contra o rename,
/// o que podia descartar a atualização.)
pub fn limpar_restos() {
    std::thread::spawn(|| {
        let Ok(exe) = std::env::current_exe() else { return };
        let Some(nome) = exe.file_name().map(|n| n.to_string_lossy().to_string()) else {
            return;
        };
        let antigo = exe.with_file_name(format!("{nome}.old"));
        // `.part` de um download interrompido nunca deve ser aplicado.
        let part = exe.with_file_name(format!("{nome}.new.part"));
        let _ = fs::remove_file(&part);
        for _ in 0..6 {
            if !antigo.exists() || fs::remove_file(&antigo).is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

/// Baixa o `.exe` da release para `destino`, reportando progresso.
/// grava primeiro em `destino.part` e só renomeia no fim: um download
/// interrompido nunca deixa um `.new` pela metade para ser aplicado.
pub fn baixar(rel: &Release, destino: &Path, prog: &dyn Fn(u64, u64)) -> Result<(), String> {
    let asset = rel.asset.as_ref().ok_or_else(|| {
        format!(
            "A release {} não tem um arquivo .exe anexado. Publique o executável na release.",
            rel.tag
        )
    })?;
    let resp = http::get_prog(&asset.url, 600, prog)
        .map_err(|e| format!("Falha ao baixar {}: {e}", asset.nome))?;
    if resp.status != 200 {
        return Err(format!(
            "O GitHub respondeu com erro {} ao baixar {}.",
            resp.status, asset.nome
        ));
    }
    if resp.bytes.len() < 2 || &resp.bytes[..2] != b"MZ" {
        return Err(format!("{} não parece ser um executável do Windows.", asset.nome));
    }
    if asset.tamanho > 0 && resp.bytes.len() as u64 != asset.tamanho {
        return Err(format!(
            "Download incompleto de {}: {} de {} bytes. Tente novamente.",
            asset.nome,
            resp.bytes.len(),
            asset.tamanho
        ));
    }
    let part = PathBuf::from(format!("{}.part", destino.display()));
    fs::write(&part, &resp.bytes)
        .map_err(|e| format!("Não foi possível salvar a atualização: {e}"))?;
    let _ = fs::remove_file(destino);
    if let Err(e) = fs::rename(&part, destino) {
        let _ = fs::remove_file(&part);
        return Err(format!("Não foi possível concluir o download da atualização: {e}"));
    }
    Ok(())
}

/// Solicita o fechamento do aplicativo para que a atualização possa ser aplicada
/// na próxima inicialização. O rename do .exe.new para o executável ocorre no startup
/// de main.rs quando detecta o arquivo .new ao lado do executável.
pub fn aplicar_e_reiniciar(_novo: &Path) -> Result<(), String> {
    Ok(())
}
