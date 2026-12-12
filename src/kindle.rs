//! Envio de documentos para o Kindle — port de kindle.py.
//! Dois caminhos: e-mail (SMTP com TLS obrigatório) e USB.
use lettre::message::{Attachment, Mailbox, Message, MultiPart, SinglePart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{SmtpTransport, Transport};
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

pub const LIMITE_MB: f64 = 50.0;
pub const LIMITE_MB_GMAIL: f64 = 25.0;

pub const EXT_EMAIL: [&str; 8] = [".epub", ".pdf", ".docx", ".doc", ".txt", ".rtf", ".htm", ".html"];
pub const EXT_USB_NATIVAS: [&str; 3] = [".epub", ".pdf", ".txt"];
pub const PREFERENCIA: [&str; 4] = ["EPUB", "PDF", "DOCX", "DOC"];

/// nome -> (servidor SMTP, porta). Todos exigem "senha de app".
pub fn presets() -> Vec<(&'static str, &'static str, u16)> {
    vec![
        ("Gmail", "smtp.gmail.com", 587),
        ("Outlook / Hotmail", "smtp-mail.outlook.com", 587),
        ("Yahoo", "smtp.mail.yahoo.com", 587),
        ("Outro", "", 587),
    ]
}

pub fn email_valido(s: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$").unwrap())
        .is_match(s.trim())
}

fn mime_para(ext: &str) -> &'static str {
    match ext {
        ".epub" => "application/epub+zip",
        ".pdf" => "application/pdf",
        ".docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        ".doc" => "application/msword",
        ".txt" => "text/plain",
        ".rtf" => "application/rtf",
        ".htm" | ".html" => "text/html",
        _ => "application/octet-stream",
    }
}

#[derive(Debug)]
pub struct ErroKindle(pub String);

impl std::fmt::Display for ErroKindle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}
impl std::error::Error for ErroKindle {}

fn montar_mensagem(
    arquivo: &Path,
    kindle_email: &str,
    remetente: &str,
    assunto: &str,
) -> Result<Message, ErroKindle> {
    let ext = arquivo
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
        .unwrap_or_default();
    if !arquivo.is_file() {
        return Err(ErroKindle("O arquivo não foi encontrado no disco.".into()));
    }
    if !EXT_EMAIL.contains(&ext.as_str()) {
        return Err(ErroKindle(format!(
            "A Amazon não aceita arquivos {} por e-mail.",
            ext.trim_start_matches('.')
        )));
    }
    let bytes = std::fs::read(arquivo).map_err(|e| ErroKindle(format!("Não foi possível ler o arquivo: {e}")))?;
    let filename = arquivo
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "documento".into());
    let corpo = SinglePart::builder()
        .header(lettre::message::header::ContentType::TEXT_PLAIN)
        .body("Documento enviado pelo MIA Launcher.".to_string());
    let anexo = Attachment::new(filename)
        .body(bytes, mime_para(&ext).parse().unwrap_or_else(|_| "application/octet-stream".parse().unwrap()));
    let msg = Message::builder()
        .from(Mailbox::new(None, remetente.parse().map_err(|_| ErroKindle("E-mail de envio inválido.".into()))?))
        .to(Mailbox::new(None, kindle_email.parse().map_err(|_| ErroKindle("E-mail do Kindle inválido.".into()))?))
        .subject(if assunto.is_empty() { "Documento enviado pelo MIA Launcher".into() } else { assunto.to_string() })
        .multipart(MultiPart::mixed().singlepart(corpo).singlepart(anexo))
        .map_err(|e| ErroKindle(format!("Não foi possível montar o e-mail: {e}")))?;
    Ok(msg)
}

/// Envia o arquivo para o Kindle. Erros viram ErroKindle com mensagem amigável.
pub fn enviar_por_email(
    arquivo: &Path,
    kindle_email: &str,
    remetente: &str,
    senha: &str,
    servidor: &str,
    porta: u16,
    assunto: &str,
) -> Result<(), ErroKindle> {
    let kindle_email = kindle_email.trim();
    let remetente = remetente.trim();
    if !email_valido(kindle_email) || !email_valido(remetente) {
        return Err(ErroKindle("Confira o e-mail do Kindle e o seu e-mail de envio.".into()));
    }
    if servidor.trim().is_empty() {
        return Err(ErroKindle("Informe o servidor SMTP do seu provedor de e-mail.".into()));
    }
    if senha.is_empty() {
        return Err(ErroKindle("Informe a senha (de app) do seu e-mail.".into()));
    }
    let tamanho_mb = arquivo.metadata().map(|m| m.len() as f64 / (1024.0 * 1024.0)).unwrap_or(0.0);
    if tamanho_mb > LIMITE_MB {
        return Err(ErroKindle(format!(
            "O arquivo tem {:.0} MB; a Amazon aceita no máximo {} MB por e-mail.",
            tamanho_mb, LIMITE_MB as u32
        )));
    }
    if servidor.to_lowercase().contains("gmail") && tamanho_mb > LIMITE_MB_GMAIL {
        return Err(ErroKindle(format!(
            "O arquivo tem {:.0} MB; o Gmail só envia anexos de até {} MB. Use o envio por USB.",
            tamanho_mb, LIMITE_MB_GMAIL as u32
        )));
    }

    let msg = montar_mensagem(arquivo, kindle_email, remetente, assunto)?;
    let cred = Credentials::new(remetente.to_string(), senha.to_string());

    // TLS obrigatório: 465 = SSL direto (Wrapper); demais = STARTTLS obrigatório (Required).
    // Se o servidor não oferecer criptografia, o envio falha ANTES de mandar a senha.
    let builder = if porta == 465 {
        SmtpTransport::relay(servidor)
    } else {
        SmtpTransport::starttls_relay(servidor).map(|b| b.port(porta))
    };
    let builder = builder
        .map_err(|e| ErroKindle(format!("Servidor SMTP inválido: {e}")))?;
    let transport = builder
        .credentials(cred)
        .timeout(Some(Duration::from_secs(90)))
        .build();

    transport.send(&msg).map_err(|e| {
        let s = e.to_string().to_lowercase();
        if s.contains("auth") || s.contains("535") || s.contains("534") || s.contains("credentials") {
            ErroKindle(format!("O provedor recusou o login. Use uma SENHA DE APP (não a senha normal da conta) e confira o e-mail e o servidor.\n\nDetalhe do servidor: {e}"))
        } else if s.contains("starttls") || s.contains("tls") {
            ErroKindle("Esse servidor/porta não oferece conexão criptografada (STARTTLS). Por segurança o app não envia a senha sem criptografia. Use a porta 587 (STARTTLS) ou 465 (SSL).".into())
        } else if s.contains("recipient") || s.contains("sender") {
            ErroKindle("O envio foi recusado. Confira o e-mail do Kindle (…@kindle.com).".into())
        } else {
            ErroKindle(format!("Não foi possível enviar: {e}"))
        }
    })?;
    Ok(())
}

/// Escolhe o melhor arquivo existente: EPUB > PDF > DOCX > DOC.
pub fn melhor_arquivo(caminhos_por_formato: &std::collections::HashMap<String, PathBuf>) -> Option<PathBuf> {
    for fmt in PREFERENCIA {
        if let Some(c) = caminhos_por_formato.get(fmt) {
            if c.is_file() {
                return Some(c.clone());
            }
        }
    }
    None
}

// ---------------------------------------------------------------- USB
#[cfg(windows)]
fn rotulo_volume(raiz: &str) -> String {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::GetVolumeInformationW;
    let wide: Vec<u16> = std::ffi::OsStr::new(raiz).encode_wide().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 261];
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            buf.as_mut_ptr(),
            261,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).to_lowercase()
}

#[cfg(not(windows))]
fn rotulo_volume(raiz: &str) -> String {
    Path::new(raiz)
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

/// Verifica se uma unidade USB é realmente um Kindle.
fn verificar_eh_kindle(pasta_raiz: &Path) -> bool {
    let docs = pasta_raiz.join("documents");
    if !docs.is_dir() {
        return false;
    }
    // pasta 'system' (padrão Kindle)
    if !pasta_raiz.join("system").is_dir() {
        return false;
    }
    for arquivo in [".activecontent.sis", ".metadata.bin", "kindle.db"] {
        if pasta_raiz.join(arquivo).exists() {
            return true;
        }
    }
    let raiz_str = format!("{}\\", pasta_raiz.to_string_lossy().trim_end_matches(['\\', '/']));
    rotulo_volume(&raiz_str).contains("kindle")
}

/// Procura um Kindle conectado por USB e devolve a pasta 'documents' (ou None).
pub fn localizar_kindle_usb() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        for letra in b'C'..=b'Z' {
            let raiz = PathBuf::from(format!("{}:\\", letra as char));
            if raiz.join("documents").is_dir() && verificar_eh_kindle(&raiz) {
                return Some(raiz.join("documents"));
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let mut candidatos: Vec<PathBuf> = Vec::new();
        for base in ["/Volumes", "/media", "/run/media"] {
            if let Ok(rd) = std::fs::read_dir(base) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        if base == "/Volumes" {
                            candidatos.push(p);
                        } else if let Ok(rd2) = std::fs::read_dir(&p) {
                            for e2 in rd2.flatten() {
                                candidatos.push(e2.path());
                            }
                        }
                    }
                }
            }
        }
        candidatos.into_iter().find_map(|r| {
            if r.join("documents").is_dir() && verificar_eh_kindle(&r) {
                Some(r.join("documents"))
            } else {
                None
            }
        })
    }
}

pub fn copiar_para_kindle_usb(arquivo: &Path, pasta_documents: &Path) -> Result<PathBuf, ErroKindle> {
    let destino = pasta_documents.join(arquivo.file_name().unwrap_or_default());
    std::fs::copy(arquivo, &destino)
        .map_err(|e| ErroKindle(format!("Não foi possível copiar para o Kindle: {e}")))?;
    Ok(destino)
}
