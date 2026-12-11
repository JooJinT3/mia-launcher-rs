mod app;
mod config;
mod converter;
mod covers;
mod credentials;
mod db;
mod http;
mod kindle;
mod paths;
mod site;
mod som;
mod text;
mod updater;
mod works;

use app::MiaApp;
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
    // modo gráfico: desanexa o console que o Windows abre junto com o exe
    unsafe {
        windows_sys::Win32::System::Console::FreeConsole();
    }
    db::inicializar_banco().ok();

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1240.0, 780.0])
            .with_min_inner_size([1000.0, 650.0])
            .with_title("MIA LAUNCHER // BIBLIOTECA REVOLUCIONÁRIA"),
        ..Default::default()
    };
    eframe::run_native(
        "MIA Launcher",
        options,
        Box::new(|cc| Ok(Box::new(MiaApp::new(cc)))),
    )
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
