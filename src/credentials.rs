//! Senha de app do e-mail no cofre do sistema operacional (Credential Manager do Windows),
//! uma entrada por conta SMTP — equivalente ao credenciais.py (keyring).

const SERVICO: &str = "MIA_Launcher";

fn entrada(conta: &str) -> Result<keyring::Entry, keyring::Error> {
    keyring::Entry::new(SERVICO, conta.trim())
}

pub fn cofre_disponivel() -> bool {
    // No Windows o backend é o WinVaultKeyring (DPAPI); testamos com uma conta fictícia.
    match entrada("__probe__") {
        Ok(e) => {
            // get_password numa conta inexistente devolve NoEntry — o que importa é o backend existir
            matches!(e.get_password(), Err(keyring::Error::NoEntry))
        }
        Err(_) => false,
    }
}

pub fn motivo_indisponivel() -> String {
    "Este computador não tem um cofre de senhas utilizável. \
     No Windows ele é o Gerenciador de Credenciais."
        .to_string()
}

pub fn guardar_senha(conta: &str, senha: &str) -> Result<(), String> {
    let conta = conta.trim();
    if conta.is_empty() || senha.is_empty() {
        return Err("Informe o e-mail e a senha.".into());
    }
    entrada(conta)
        .and_then(|e| e.set_password(senha))
        .map_err(|e| format!("Não foi possível gravar no cofre de senhas: {e}"))
}

pub fn ler_senha(conta: &str) -> String {
    let conta = conta.trim();
    if conta.is_empty() {
        return String::new();
    }
    entrada(conta)
        .and_then(|e| e.get_password())
        .unwrap_or_default()
}

pub fn apagar_senha(conta: &str) {
    let conta = conta.trim();
    if conta.is_empty() {
        return;
    }
    if let Ok(e) = entrada(conta) {
        let _ = e.delete_credential();
    }
}
