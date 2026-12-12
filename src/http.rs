//! HTTP com a mesma política do app Python: User-Agent próprio, retries em 429/5xx,
//! timeout e pausa opcional entre requisições durante a sincronização completa.
use reqwest::blocking::Client;
use reqwest::header::{HeaderMap, HeaderValue, USER_AGENT};
use scraper::Html;
use std::io::Read;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::Duration;

pub const BIBLIOTECA_URL: &str = "https://www.marxists.org/portugues/biblioteca.htm";
pub const BIBLIOTECA_URL_REAL: &str = BIBLIOTECA_URL;
pub const INDICE_URL: &str = "https://www.marxists.org/portugues/index.htm";
pub const EBOOKS_URL: &str = "https://www.marxists.org/portugues/ebooks/index.htm";
pub const DICIONARIO_URL: &str = "https://www.marxists.org/portugues/dicionario/index.htm";
pub const TEMATICA_URL: &str = "https://www.marxists.org/portugues/tematica/index.htm";

/// >0 durante a sincronização completa, para não sobrecarregar o site (equivale a ATRASO_REQUISICAO).
static ATRASO_US: AtomicU64 = AtomicU64::new(0);
static PARAR: AtomicBool = AtomicBool::new(false);

pub fn set_atraso(segundos: f64) {
    ATRASO_US.store((segundos * 1_000_000.0) as u64, Ordering::Relaxed);
}

pub fn parou() -> bool {
    PARAR.load(Ordering::Relaxed)
}

pub struct Resp {
    pub status: u16,
    pub bytes: Vec<u8>,
}

fn cliente() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) MIA-Launcher-RS/1.0"),
        );
        Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(40))
            .build()
            .expect("reqwest client")
    })
}

/// Cliente para downloads longos (atualizações), sem o limite de 40s.
fn cliente_longo() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) MIA-Launcher-RS/1.0"),
        );
        Client::builder()
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(600))
            .build()
            .expect("reqwest client longo")
    })
}

fn dormir_atraso() {
    let us = ATRASO_US.load(Ordering::Relaxed);
    if us > 0 {
        std::thread::sleep(Duration::from_micros(us));
    }
    if parou() {
        // sincronização cancelada: acorda rápido devolvendo erro de cancelamento
    }
}

/// GET com retries simples (3 tentativas) para 429/5xx e erros de rede.
/// Devolve Err(String) em falha; falhas temporárias vs permanentes ficam a cargo do chamador
/// olhando o status (0 = erro de rede).
pub fn get(url: &str, timeout_secs: u64) -> Result<Resp, String> {
    get_inner(url, timeout_secs, None)
}

/// GET com callback de progresso (bytes lidos, content-length total ou 0 se desconhecido).
pub fn get_prog(url: &str, timeout_secs: u64, prog: &dyn Fn(u64, u64)) -> Result<Resp, String> {
    get_inner(url, timeout_secs, Some(prog))
}

fn get_inner(url: &str, timeout_secs: u64, prog: Option<&dyn Fn(u64, u64)>) -> Result<Resp, String> {
    let mut ultimo_erro = String::new();
    for tentativa in 0..3 {
        if parou() {
            return Err("Interrompido".into());
        }
        dormir_atraso();
        let req = cliente().get(url);
        // timeout por requisição via builder não é direto no blocking; o client já tem 40s.
        // para timeouts curtos (ex.: 6s) usamos um client dedicado.
        let resp = if timeout_secs <= 10 {
            cliente_curta(timeout_secs).get(url).send()
        } else if timeout_secs > 40 {
            cliente_longo().get(url).send()
        } else {
            req.send()
        };
        match resp {
            Ok(r) => {
                let status = r.status().as_u16();
                if status == 200 {
                    match ler_corpo(r, prog) {
                        Ok(b) => return Ok(Resp { status, bytes: b }),
                        Err(e) => ultimo_erro = e,
                    }
                } else if status == 429 || status >= 500 {
                    ultimo_erro = format!("HTTP {}", status);
                    std::thread::sleep(Duration::from_millis(700 * (tentativa as u64 + 1)));
                    continue;
                } else {
                    return Ok(Resp { status, bytes: Vec::new() });
                }
            }
            Err(e) => {
                ultimo_erro = e.to_string();
                std::thread::sleep(Duration::from_millis(500 * (tentativa as u64 + 1)));
            }
        }
    }
    Err(ultimo_erro)
}

/// Lê o corpo da resposta; com `prog` reporta (bytes_lidos, content_length) a cada chunk.
fn ler_corpo(mut r: reqwest::blocking::Response, prog: Option<&dyn Fn(u64, u64)>) -> Result<Vec<u8>, String> {
    let Some(cb) = prog else {
        return r.bytes().map(|b| b.to_vec()).map_err(|e| e.to_string());
    };
    let total = r.content_length().unwrap_or(0);
    let mut out = Vec::with_capacity(total.min(64 * 1024 * 1024) as usize);
    let mut chunk = [0u8; 1 << 16];
    let mut lido = 0u64;
    loop {
        match r.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&chunk[..n]);
                lido += n as u64;
                cb(lido, total);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(out)
}

fn cliente_curta(secs: u64) -> Client {
    let mut headers = HeaderMap::new();
    headers.insert(
        USER_AGENT,
        HeaderValue::from_static("Mozilla/5.0 (Windows NT 10.0; Win64; x64) MIA-Launcher-RS/1.0"),
    );
    Client::builder()
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(secs))
        .build()
        .unwrap_or_else(|_| cliente().clone())
}

pub fn html_da_resposta(bytes: &[u8]) -> Html {
    Html::parse_document(&String::from_utf8_lossy(bytes))
}

/// Versão cacheada de baixar_soup para reuso dentro de uma mesma operação de sync.
pub fn get_html(url: &str, timeout_secs: u64) -> Result<(u16, Option<Html>), String> {
    let resp = get(url, timeout_secs)?;
    if resp.status != 200 {
        return Ok((resp.status, None));
    }
    Ok((200, Some(html_da_resposta(&resp.bytes))))
}
