mod app;
mod config;
mod converter;
mod covers;
mod credentials;
mod db;
mod http;
mod kindle;
mod model;
mod paths;
mod site;
mod som;
mod text;
mod theme;
mod updater;
mod works;

use app::MiaApp;
use std::fs;
use std::sync::atomic::AtomicBool;

fn main() -> eframe::Result<()> {
    // PDFs malformados fazem lopdf/pdf-extract dar panic interno;
    // esses panics já são capturados com catch_unwind — aqui só
    // evitamos que o hook padrão polua o console a cada ocorrência.
    std::panic::set_hook(Box::new(|info| {
        let loc = info.location().map(|l| l.file().to_string()).unwrap_or_default();
        if !(loc.contains("adobe-cmap-parser") || loc.contains("lopdf")) {
            eprintln!("thread '{}' panicked: {info}", std::thread::current().name().unwrap_or("?"));
        }
    }));
    if std::env::args().any(|a| a == "--selftest") {
        std::process::exit(selftest());
    }
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--check-update") {
        let repo = args.get(i + 1).map(|s| s.as_str()).unwrap_or(updater::REPO_PADRAO);
        std::process::exit(check_update(repo));
    }
    if args.iter().any(|a| a == "--index") {
        std::process::exit(indexar_cli());
    }
    if let Some(i) = args.iter().position(|a| a == "--busca") {
        let termo = args.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        std::process::exit(buscar_cli(termo));
    }
    if let Some(i) = args.iter().position(|a| a == "--sugestoes") {
        let termo = args.get(i + 1).map(|s| s.as_str()).unwrap_or("");
        std::process::exit(sugestoes_cli(termo));
    }
    // modo gráfico: desanexa o console que o Windows abre junto com o exe
    unsafe {
        windows_sys::Win32::System::Console::FreeConsole();
    }
    db::inicializar_banco().ok();

    // Aplica uma atualização baixada (.new) ANTES de qualquer limpeza.
    // No Windows o executável em uso não pode ser sobrescrito, mas pode ser
    // renomeado: exe -> .old e depois .new -> exe (com rollback em caso de falha).
    let mut exe_atualizado: Option<std::path::PathBuf> = None;
    if let Ok(exe) = std::env::current_exe() {
        if aplicar_atualizacao(&exe) {
            exe_atualizado = Some(exe);
        }
    }

    if let Some(exe) = exe_atualizado {
        // Marca no config que a atualização foi aplicada (e qual tag foi aplicada),
        // para o app não anunciar de novo a mesma versão após reiniciar.
        let mut cfg = config::carregar_ui_config();
        let pendente = config::get_str(&cfg, "update_pendente");
        cfg.insert("update_aplicado".into(), serde_json::json!(true));
        if !pendente.is_empty() {
            cfg.insert("update_aplicado_tag".into(), serde_json::json!(pendente));
            cfg.remove("update_pendente");
        }
        config::salvar_ui_config(&cfg);

        // A imagem já carregada em memória ainda é a antiga; sobe o executável
        // novo e encerra este processo. Na próxima abertura o app já é a versão nova.
        // Stdio nulo: depois de FreeConsole os handles padrão são inválidos e
        // CreateProcess falharia com ERROR_INVALID_HANDLE.
        let spawn = std::process::Command::new(&exe)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        if spawn.is_ok() {
            std::process::exit(0);
        }
    }

    updater::limpar_restos();
    // Higiene em segundo plano: remove PDFs corrompidos/páginas de erro baixadas antes.
    std::thread::spawn(works::limpar_pdfs_invalidos);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([1000.0, 650.0])
            .with_icon(icone_mia())
            .with_title("MIA LAUNCHER // BIBLIOTECA REVOLUCIONÁRIA"),
        ..Default::default()
    };
    eframe::run_native(
        "MIA Launcher",
        options,
        Box::new(|cc| Ok(Box::new(MiaApp::new(cc)))),
    )
}

/// Ícone da janela: cartaz vermelho com estrela dourada e moldura creme.
fn icone_mia() -> egui::IconData {
    let n = 64u32;
    let mut rgba = vec![0u8; (n * n * 4) as usize];
    let vermelho = [0xD0u8, 0x00, 0x00];
    let creme = [0xF2u8, 0xED, 0xE4];
    let ouro = [0xFFu8, 0xC4, 0x00];
    let escuro = [0x6Eu8, 0x00, 0x00];
    for y in 0..n {
        for x in 0..n {
            // canto inferior direito recortado (chanfro)
            let chanfro = (x + y) > 108;
            if chanfro {
                continue;
            }
            let mut c = vermelho;
            // faixa diagonal escura no rodapé
            if (y as f32 - (x as f32 * 0.35 + 36.0)).abs() < 5.0 && y > 40 {
                c = escuro;
            }
            // moldura creme
            if x < 4 || y < 4 || x >= n - 4 || y >= n - 4 {
                c = creme;
            } else if x == 5 || y == 5 || x == n - 6 || y == n - 6 {
                c = ouro;
            }
            let idx = ((y * n + x) * 4) as usize;
            rgba[idx] = c[0];
            rgba[idx + 1] = c[1];
            rgba[idx + 2] = c[2];
            rgba[idx + 3] = 255;
        }
    }
    // estrela dourada de 5 pontas no centro
    for i in 0..5u32 {
        let a0 = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::TAU / 5.0;
        let a1 = a0 + std::f32::consts::TAU / 10.0;
        let a2 = a0 + std::f32::consts::TAU / 5.0;
        let p0 = (31.5 + 17.0 * a0.cos(), 31.5 + 17.0 * a0.sin());
        let p1 = (31.5 + 7.0 * a1.cos(), 31.5 + 7.0 * a1.sin());
        let p2 = (31.5 + 17.0 * a2.cos(), 31.5 + 17.0 * a2.sin());
        let min_x = p0.0.min(p1.0).min(p2.0).floor() as i32;
        let max_x = p0.0.max(p1.0).max(p2.0).ceil() as i32;
        let min_y = p0.1.min(p1.1).min(p2.1).floor() as i32;
        let max_y = p0.1.max(p1.1).max(p2.1).ceil() as i32;
        for y in min_y..=max_y {
            for x in min_x..=max_x {
                if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                    continue;
                }
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let s = |a: (f32, f32), b: (f32, f32), p: (f32, f32)| {
                    (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)
                };
                let d1 = s(p0, p1, (px, py));
                let d2 = s(p1, p2, (px, py));
                let d3 = s(p2, p0, (px, py));
                if (d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0) || (d1 <= 0.0 && d2 <= 0.0 && d3 <= 0.0) {
                    let idx = ((y as u32 * n + x as u32) * 4) as usize;
                    rgba[idx] = ouro[0];
                    rgba[idx + 1] = ouro[1];
                    rgba[idx + 2] = ouro[2];
                    rgba[idx + 3] = 255;
                }
            }
        }
    }
    egui::IconData { rgba, width: n, height: n }
}

// ---------------------------------------------------------------- atualização
/// Troca o executável `exe` pelo arquivo `"{exe}.new"` baixado do GitHub.
///
/// No Windows, um executável em execução não pode ser substituído diretamente
/// (MoveFileEx falha), mas pode ser renomeado. Sequência:
/// 1. valida que o `.new` parece um executável (cabeçalho MZ);
/// 2. renomeia o exe atual para `.old`;
/// 3. move o `.new` para o nome original;
/// 4. se o passo 3 falhar, devolve o `.old` ao lugar (rollback).
fn aplicar_atualizacao(exe: &std::path::Path) -> bool {
    let Some(dir) = exe.parent() else { return false };
    let nome = exe
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| updater::ARQUIVO_EXE.to_string());
    let novo = dir.join(format!("{nome}.new"));
    if !novo.exists() {
        return false;
    }
    if !parece_exe(&novo) {
        // Download corrompido/incompleto: descarta para não tentar de novo em loop.
        let _ = fs::remove_file(&novo);
        return false;
    }
    let antigo = dir.join(format!("{nome}.old"));
    let _ = fs::remove_file(&antigo);

    // Renomear o exe em uso pode falhar se um antivírus/varredura estiver segurando
    // o arquivo; tenta algumas vezes antes de desistir (nova tentativa no próximo start).
    for _ in 0..10 {
        if fs::rename(exe, &antigo).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    if exe.exists() {
        return false;
    }
    for _ in 0..10 {
        if fs::rename(&novo, exe).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    // Rollback: devolve o executável antigo ao nome original.
    let _ = fs::rename(&antigo, exe);
    false
}

/// `true` se o arquivo parece um executável PE do Windows (cabeçalho "MZ").
fn parece_exe(caminho: &std::path::Path) -> bool {
    use std::io::Read;
    if fs::metadata(caminho).map(|m| m.len() < 1024).unwrap_or(true) {
        return false;
    }
    fs::File::open(caminho)
        .and_then(|mut f| {
            let mut cabecalho = [0u8; 2];
            f.read_exact(&mut cabecalho).map(|_| cabecalho == *b"MZ")
        })
        .unwrap_or(false)
}

// ---------------------------------------------------------------- selftest
fn check_update(repo: &str) -> i32 {
    println!("== MIA Launcher — verificação de atualização ==");
    println!("Repositório: {repo}");
    println!("Versão atual: {}", updater::versao_atual());
    match updater::buscar(repo) {
        Ok(r) => {
            println!("Última release: {}", r.tag);
            println!("Página: {}", r.url);
            if updater::mais_nova(&r.tag, updater::versao_atual()) {
                println!("RESULTADO: ATUALIZAÇÃO DISPONÍVEL");
                0
            } else {
                println!("RESULTADO: já está na versão mais recente");
                2
            }
        }
        Err(e) => {
            eprintln!("RESULTADO: falha — {e}");
            1
        }
    }
}

/// Mostra as sugestões de título como o dropdown da interface, para validação.
fn sugestoes_cli(termo: &str) -> i32 {
    if termo.trim().is_empty() {
        eprintln!("Uso: mia-launcher-rs.exe --sugestoes \"termo\"");
        return 1;
    }
    if let Err(e) = db::inicializar_banco() {
        eprintln!("Banco falhou: {e}");
        return 1;
    }
    let chave_de = |s: &str| {
        let t = text::tokens_relevantes(s).join(" ");
        if t.is_empty() { text::norm(s) } else { t }
    };
    let q = chave_de(termo);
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
    let mut achados: Vec<(u8, usize, String)> = titulos
        .into_iter()
        .filter_map(|t| {
            let p = text::pontuar_sugestao(&chave_de(&t), &q);
            if p == 0 {
                None
            } else {
                Some((p, chave_de(&t).chars().count(), t))
            }
        })
        .collect();
    achados.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
    });
    println!("Sugestões para: {termo}");
    println!("Resultados: {}", achados.len());
    for (p, _, t) in achados.iter().take(20) {
        println!("  [{p}] {t}");
    }
    0
}

/// Busca no banco usando o mesmo ranking da interface, para validação rápida.
fn buscar_cli(termo: &str) -> i32 {
    if termo.trim().is_empty() {
        eprintln!("Uso: mia-launcher-rs.exe --busca \"termo\"");
        return 1;
    }
    if let Err(e) = db::inicializar_banco() {
        eprintln!("Banco falhou: {e}");
        return 1;
    }
    let rows = db::consultar(
        "SELECT id, autor, titulo, ano, url, capa_url FROM obras",
        &[],
    )
    .unwrap_or_default();
    let mut ranked: Vec<(i32, text::Obra)> = rows
        .into_iter()
        .filter_map(|o| text::pontuar_busca(termo, &o.titulo, &o.autor, &o.ano).map(|p| (p, o)))
        .collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0));
    println!("Busca por: {termo}");
    println!("Resultados: {}", ranked.len());
    for (p, o) in ranked.iter().take(20) {
        println!("  [{p:>4}] {} — {} ({})", o.autor, o.titulo, o.ano);
    }
    if ranked.is_empty() {
        eprintln!("Nenhum resultado.");
        2
    } else {
        0
    }
}

/// Pré-indexa os títulos do acervo no terminal (sem abrir a interface).
/// Útil para validar a indexação e preparar uma instalação offline.
fn indexar_cli() -> i32 {
    if let Err(e) = db::inicializar_banco() {
        eprintln!("Banco falhou: {e}");
        return 1;
    }
    println!("== MIA Launcher — índice rápido de títulos ==");
    let autores = site::obter_autores_mia(false);
    if autores.is_empty() {
        eprintln!("Nenhum autor encontrado (sem conexão?).");
        return 1;
    }
    println!("Autores conhecidos: {}", autores.len());
    let parar = AtomicBool::new(false);
    let (obras, feitos, total, falhas) = site::indexar_acervo(&autores, &parar, &|f, t, nome| {
        if f % 10 == 0 || f == t {
            println!("  [{f}/{t}] {nome}");
        }
    });
    println!("\nObras novas: {obras}");
    println!("Fontes percorridas: {feitos}/{total}");
    println!("Falhas: {}", falhas.len());
    for f in &falhas {
        eprintln!("  - {f}");
    }
    if falhas.is_empty() { 0 } else { 2 }
}

fn ok(nome: &str, detalhe: &str) {
    println!("  [OK] {} — {}", nome, detalhe);
}
fn falha(nome: &str, detalhe: &str) {
    println!("  [FALHA] {} — {}", nome, detalhe);
}

fn selftest() -> i32 {
    let mut falhas = 0;
    println!("== MIA Launcher RS — selftest ==\n");
    if let Err(e) = db::inicializar_banco() {
        println!("Banco falhou: {e}");
        return 1;
    }
    ok("banco", &format!("{}", paths::db_path().display()));

    // T1: índice de autores
    println!("\n[T1] Scraping do índice de autores...");
    let autores = site::ler_autores_do_site();
    if autores.is_empty() {
        falha("autores", "índice vazio");
        falhas += 1;
    } else {
        ok("autores", &format!("{} autores encontrados", autores.len()));
        for (n, u) in autores.iter().take(3) {
            println!("       ex: {} -> {}", n, u);
        }
    }

    // T2: obras de um autor (BFS limitado a 30 páginas)
    println!("\n[T2] Varredura de obras de um autor...");
    let ja_sync = db::autores_sincronizados();
    let alvo = autores
        .iter()
        .find(|(n, _)| n.to_lowercase().contains("lenin") && !ja_sync.contains(n.as_str()))
        .or_else(|| autores.iter().find(|(n, _)| !ja_sync.contains(n.as_str())))
        .or_else(|| autores.iter().next());
    if let Some((nome, url)) = alvo {
        let parar = AtomicBool::new(false);
        match site::carregar_obras_autor(nome, url, &parar, &|_| {}, 5) {
            Ok(n) => ok("obras do autor", &format!("{} obras de '{}'", n, nome)),
            Err(e) => {
                falha("obras do autor", &e.mensagem);
                falhas += 1;
            }
        }
    }

    // T3: download + geração de formatos a partir do banco
    println!("\n[T3] Download e conversão de obras...");
    let dict = autores.clone();
    let obras = db::obras_do_autor("Vladimir Lenin", &dict, None, None);
    let obra_pdf = obras.iter().find(|o| o.url.to_lowercase().ends_with(".pdf"));
    let obra_html = obras.iter().find(|o| !o.url.to_lowercase().ends_with(".pdf"));

    let mut testar = |rotulo: &str, autor: &str, titulo: &str, ano: &str, url: &str, formatos: &[&str]| {
        for fmt in formatos {
            print!("       {} -> {}: ", rotulo, fmt);
            match works::baixar_obra(autor, titulo, ano, url, fmt, None) {
                Ok(p) => {
                    let tam = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    let valido = converter::arquivo_valido(&p);
                    if valido {
                        ok(fmt, &format!("{} ({} KB)", p.display(), tam / 1024));
                    } else {
                        falha(fmt, &format!("arquivo inválido: {}", p.display()));
                        falhas += 1;
                    }
                }
                Err(e) => {
                    falha(fmt, &e.to_string());
                    falhas += 1;
                }
            }
        }
    };

    if let Some(o) = obra_pdf {
        testar("PDF", &o.autor, &o.titulo, &o.ano, &o.url, &["PDF", "EPUB", "DOCX"]);
    } else {
        println!("       (nenhuma obra .pdf de Lenin no banco)");
    }
    if let Some(o) = obra_html {
        testar("HTML", &o.autor, &o.titulo, &o.ano, &o.url, &["EPUB", "PDF"]);
    } else {
        // qualquer obra HTML do banco (ex.: sincronizadas via T2)
        let htmls = db::consultar(
            "SELECT id, autor, titulo, ano, url, capa_url FROM obras WHERE url NOT LIKE '%.pdf' LIMIT 1",
            &[],
        )
        .unwrap_or_default();
        if let Some(o) = htmls.first() {
            testar("HTML", &o.autor, &o.titulo, &o.ano, &o.url, &["EPUB", "PDF"]);
        } else {
            println!("       (nenhuma obra HTML no banco)");
        }
    }

    // T4: capa construtivista
    println!("\n[T4] Geração de capa...");
    let capa = std::env::temp_dir().join("mia_selftest_capa.png");
    match covers::gerar_capa_construtivista("Karl Marx", "O Capital", "1867", &capa) {
        Ok(p) => ok("capa", &format!("{} ({} KB)", p.display(), std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0) / 1024)),
        Err(e) => {
            falha("capa", &e);
            falhas += 1;
        }
    }

    println!("\n== Resultado: {} falha(s) ==", falhas);
    falhas
}

#[cfg(test)]
mod testes {
    use super::*;

    fn fake_exe(tamanho: usize, marcador: &[u8]) -> Vec<u8> {
        let mut dados = vec![0u8; tamanho];
        dados[..2].copy_from_slice(b"MZ");
        dados[2..2 + marcador.len()].copy_from_slice(marcador);
        dados
    }

    fn pasta_teste(nome: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("mia_upd_{nome}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn aplica_atualizacao_trocando_executavel() {
        let dir = pasta_teste("ok");
        let exe = dir.join("app.exe");
        let novo = dir.join("app.exe.new");
        fs::write(&exe, fake_exe(2048, b"versao-antiga")).unwrap();
        fs::write(&novo, fake_exe(2048, b"versao-nova")).unwrap();

        assert!(aplicar_atualizacao(&exe));
        assert!(exe.exists());
        assert!(!novo.exists());
        let bytes = fs::read(&exe).unwrap();
        assert_eq!(&bytes[2..13], b"versao-nova");
        assert!(dir.join("app.exe.old").exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn descarta_arquivo_invalido_e_mantem_exe() {
        let dir = pasta_teste("invalido");
        let exe = dir.join("app.exe");
        let novo = dir.join("app.exe.new");
        fs::write(&exe, fake_exe(2048, b"versao-antiga")).unwrap();
        fs::write(&novo, b"isto nao e um executavel").unwrap();

        assert!(!aplicar_atualizacao(&exe));
        assert!(exe.exists());
        assert!(!novo.exists(), "arquivo inválido deve ser removido");
        let bytes = fs::read(&exe).unwrap();
        assert_eq!(&bytes[2..15], b"versao-antiga");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sem_arquivo_new_nao_faz_nada() {
        let dir = pasta_teste("semnew");
        let exe = dir.join("app.exe");
        fs::write(&exe, fake_exe(2048, b"versao-atual")).unwrap();

        assert!(!aplicar_atualizacao(&exe));
        assert!(exe.exists());
        assert!(!dir.join("app.exe.old").exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
