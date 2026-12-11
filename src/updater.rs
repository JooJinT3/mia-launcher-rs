//! Verificação de atualizações pelo GitHub Releases.
//!
//! Consulta `https://api.github.com/repos/<owner>/<repo>/releases/latest`
//! e compara a tag com a versão compilada (`CARGO_PKG_VERSION`).
use crate::http;

/// Repositório padrão — pode ser trocado em Configurações.
pub const REPO_PADRAO: &str = "JooJinT3/mia-launcher-rs";

#[derive(Clone, Debug)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub notas: String,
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
    Ok(Release { tag, url, notas })
}
