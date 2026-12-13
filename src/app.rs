//! MIA Launcher — Neon Minimalist Library Interface
use crate::config::*;
use crate::covers;
use crate::credentials;
use crate::db;
use crate::kindle::{self};
use crate::model::{Aba, CardObra, Msg, Sugestao};
use crate::paths;
use crate::site;
use crate::som;
use crate::text::*;
use crate::theme::Tema;
use crate::updater;
use crate::works::{self};
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use fastrand::Rng;

// ------------------------------------------------------------------ data structures

// ------------------------------------------------------------------ APP STATE
const POR_PAGINA: usize = 20;

pub struct MiaApp {
    ctx: egui::Context,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    tema: Tema,
    
    autores: HashMap<String, String>,
    autores_carregando: bool,
    aba: Aba,
    formato: String,
    filtro_autor: String,
    filtro_ano: String,
    anos_autor: Vec<String>,
    filtro_titulo: String,
    busca_global: String,
    titulos_cache: Option<Vec<(String, String)>>,
    sugestao_aberta: std::collections::HashSet<Sugestao>,
    sugestao_hover: Option<Sugestao>,
    autor_selecionado: Option<String>,
    obras: Vec<CardObra>,
    pagina: usize,
    titulo_topo: String,
    subtitulo: String,
    
    capas: HashMap<String, egui::TextureHandle>,
    capas_pedidas: std::collections::HashSet<String>,
    
    sync_pendente: Option<Arc<AtomicBool>>,
    sync_fim_pendente: bool,
    indice_pendente: Option<Arc<AtomicBool>>,
    stats: (i64, i64),
    
    janela_kindle: bool,
    janela_ui: bool,
    janela_erro: Option<String>,
    janela_ok: Option<String>,
    repo_github: String,
    verificando_update: bool,
    update_check_manual: bool,
    update_disponivel: Option<updater::Release>,
    update_progresso: Option<(u64, u64)>,
    update_baixado: bool,
    update_auto: bool,
    update_auto_feito: bool,
    janela_update: bool,
    janela_confirmar: Option<(String, Box<dyn FnOnce(&mut Self) + Send>)>,
    janela_kindle_envio: Option<(CardObra, Option<PathBuf>)>,
    capa_escala: u32,
    
    k_kindle_email: String,
    k_smtp_email: String,
    k_provedor: String,
    k_servidor: String,
    k_porta: u16,
    k_smtp_senha: String,
    k_lembrar: bool,
    
    atividade: Option<(String, f32)>,
    
    // Neon background animation
    bg_time: f64,
    bg_lines: Vec<NeonLine>,
    bg_grid_offset: f32,
}

#[derive(Clone)]
struct NeonLine {
    x: f32,
    y: f32,
    angle: f32,
    length: f32,
    speed: f32,
    color: egui::Color32,
    alpha: f32,
}

impl MiaApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (tx, rx) = channel();
        let cfg = carregar_config();
        let formato = get_str(&cfg, "formato").to_uppercase();
        let formato = if crate::converter::FORMATOS.contains(&formato.as_str()) { formato } else { "PDF".into() };
        let ui_cfg = carregar_ui_config();
        let tema = Tema::de_config(&ui_cfg);
        aplicar_visuals(&cc.egui_ctx, &tema);
        
        // Initialize neon background lines
        let mut rng = Rng::new();
        let mut bg_lines = Vec::new();
        for _ in 0..12 {
            bg_lines.push(NeonLine {
                x: rng.f32() * 1920.0,
                y: rng.f32() * 1080.0,
                angle: rng.f32() * std::f32::consts::TAU,
                length: 80.0 + rng.f32() * 200.0,
                speed: 0.5 + rng.f32() * 1.5,
                color: if rng.bool() { 
                    egui::Color32::from_rgb(0xD0, 0x00, 0x00) 
                } else { 
                    egui::Color32::from_rgb(0xFF, 0xC4, 0x00) 
                },
                alpha: 0.02 + rng.f32() * 0.05,
            });
        }
        
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            tx,
            rx,
            tema,
            autores: HashMap::new(),
            autores_carregando: true,
            aba: Aba::Catalogo,
            formato,
            filtro_autor: String::new(),
            filtro_ano: String::new(),
            anos_autor: Vec::new(),
            filtro_titulo: String::new(),
            busca_global: String::new(),
            titulos_cache: None,
            sugestao_aberta: std::collections::HashSet::new(),
            sugestao_hover: None,
            autor_selecionado: None,
            obras: Vec::new(),
            pagina: 0,
            titulo_topo: "MIA".into(),
            subtitulo: "Arquivo Revolucionário".into(),
            capas: HashMap::new(),
            capas_pedidas: std::collections::HashSet::new(),
            sync_pendente: None,
            sync_fim_pendente: false,
            indice_pendente: None,
            stats: (0, 0),
            janela_kindle: false,
            janela_ui: false,
            janela_erro: None,
            janela_ok: None,
            repo_github: {
                let r = get_str(&ui_cfg, "github_repo");
                if r.is_empty() { updater::REPO_PADRAO.to_string() } else { r }
            },
            verificando_update: false,
            update_check_manual: false,
            update_disponivel: None,
            update_progresso: None,
            update_baixado: false,
            update_auto: get_bool(&ui_cfg, "update_auto", true),
            update_auto_feito: false,
            janela_update: false,
            janela_confirmar: None,
            janela_kindle_envio: None,
            capa_escala: get_usize(&ui_cfg, "capa_escala", 3).clamp(1, 6) as u32,
            k_kindle_email: String::new(),
            k_smtp_email: String::new(),
            k_provedor: "Gmail".into(),
            k_servidor: String::new(),
            k_porta: 587,
            k_smtp_senha: String::new(),
            k_lembrar: false,
            atividade: None,
            bg_time: 0.0,
            bg_lines,
            bg_grid_offset: 0.0,
        };
        
        app.pedir_autores();
        app.carregar_config_kindle();
        app
    }
    
    fn spawn<F>(&self, f: F)
    where
        F: FnOnce(Sender<Msg>) + Send + 'static,
    {
        let tx = self.tx.clone();
        std::thread::spawn(move || f(tx));
    }
    
    fn pedir_autores(&self) {
        self.spawn(|tx| {
            let autores = site::obter_autores_mia(false);
            let _ = tx.send(Msg::Autores(autores));
        });
    }
    
    fn pedir_obras_catalogo(&self) {
        let busca = self.busca_global.trim().to_string();
        let autor = self.autor_selecionado.clone();
        let ano = {
            let a = self.filtro_ano.trim();
            if a.is_empty() || a == "Todos os Anos" { None } else { Some(a.to_string()) }
        };
        let titulo_filtro = if self.filtro_titulo.trim().is_empty() {
            None
        } else {
            Some(self.filtro_titulo.trim().to_string())
        };
        let dict = self.autores.clone();
        
        if autor.is_none() && busca.is_empty() && titulo_filtro.is_none() {
            if self.tema.show_recommendations {
                self.spawn(|tx| {
                    let baixados = db::obter_livros_baixados();
                    let recs = db::recomendar_leituras(&baixados, 12);
                    if recs.is_empty() {
                        let urls: Vec<String> = db::OBRAS_INICIAIS.iter().map(|o| o.3.to_string()).collect();
                        let marcas = vec!["?"; urls.len()].join(",");
                        let params: Vec<&dyn rusqlite::ToSql> = urls.iter().map(|u| u as &dyn rusqlite::ToSql).collect();
                        let obras = db::consultar(
                            &format!("SELECT id, autor, titulo, ano, url, capa_url FROM obras WHERE url IN ({})", marcas),
                            &params,
                        ).unwrap_or_default();
                        let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
                    } else {
                        let obras: Vec<CardObra> = recs.iter().map(CardObra::de_obra).collect();
                        let _ = tx.send(Msg::Obras(obras));
                    }
                });
            }
            return;
        }
        
        // Com um autor selecionado, a busca textual fica restrita ao acervo dele.
        if let Some(autor) = autor {
            let dict = dict.clone();
            let termo = if !busca.is_empty() { Some(busca) } else { titulo_filtro };
            self.spawn(move |tx| {
                let obras = db::obras_do_autor(&autor, &dict, ano.as_deref(), termo.as_deref());
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
            return;
        }
        
        // Busca global: título (peso maior), autor e ano, com ranqueamento em Rust.
        // Não filtramos no SQL para permitir prefixo/substring e tolerância a acentos.
        if !busca.is_empty() || titulo_filtro.is_some() {
            let termo = if !busca.is_empty() { busca } else { titulo_filtro.unwrap() };
            let ano = ano.clone();
            self.spawn(move |tx| {
                let rows = db::consultar(
                    "SELECT id, autor, titulo, ano, url, capa_url FROM obras",
                    &[],
                ).unwrap_or_default();
                let mut ranqueadas: Vec<(i32, Obra)> = rows
                    .into_iter()
                    .filter(|o| ano.as_deref().map_or(true, |a| o.ano == a))
                    .filter_map(|o| {
                        pontuar_busca(&termo, &o.titulo, &o.autor, &o.ano).map(|p| (p, o))
                    })
                    .collect();
                ranqueadas.sort_by(|a, b| {
                    b.0.cmp(&a.0).then_with(|| {
                        a.1.titulo.to_lowercase().cmp(&b.1.titulo.to_lowercase())
                    })
                });
                ranqueadas.truncate(800);
                let mut obras = deduplicar_obras(ranqueadas.into_iter().map(|(_, o)| o).collect(), None);
                obras.truncate(500);
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
            });
            return;
        }
    }
    
    fn carregar_downloads(&self) {
        self.spawn(|tx| {
            let mut cards = Vec::new();
            let todas = db::consultar("SELECT id, autor, titulo, ano, url, capa_url FROM obras", &[]).unwrap_or_default();
            let mut mapa: HashMap<String, &Obra> = HashMap::new();
            for o in &todas {
                mapa.insert(paths::nome_base(&o.autor, &o.ano, &o.titulo), o);
            }
            for fmt in paths::FORMATOS {
                let pasta = paths::pasta_formato(fmt);
                if let Ok(entradas) = std::fs::read_dir(&pasta) {
                    for e in entradas.flatten() {
                        let nome = e.file_name().to_string_lossy().to_string();
                        let ext = format!(".{}", fmt.to_lowercase());
                        if !nome.to_lowercase().ends_with(&ext) { continue; }
                        let base = nome[..nome.len() - ext.len()].to_string();
                        if let Some(obra) = mapa.get(&base) {
                            let mut card = CardObra::de_obra(obra);
                            card.fmt = Some(fmt.to_string());
                            card.caminho_local = Some(e.path());
                            cards.push(card);
                        }
                    }
                }
            }
            cards.sort_by(|a, b| a.autor.cmp(&b.autor).then_with(|| a.titulo.cmp(&b.titulo)));
            let _ = tx.send(Msg::Obras(cards));
        });
    }
    
    fn atualizar_view(&mut self) {
        match self.aba {
            Aba::Catalogo => self.pedir_obras_catalogo(),
            Aba::Downloads => self.carregar_downloads(),
        }
    }
    
    fn mudar_formato(&mut self, fmt: &str) {
        self.formato = fmt.to_string();
        let mut cfg = carregar_config();
        cfg.insert("formato".into(), serde_json::json!(fmt));
        salvar_config(&cfg);
    }
    
    /// Garante Ctrl+A / Cmd+A nas barras de busca.
    ///
    /// O `TextEdit` do egui já trata o atalho, mas alguns teclados/ambientes
    /// não enviam `modifiers.command`. Aqui também aceitamos `ctrl` e aplicamos
    /// a seleção diretamente no estado do campo.
    fn selecionar_tudo_com_ctrl_a(&self, ui: &egui::Ui, resp: &egui::Response, texto: &str) {
        if !resp.has_focus() {
            return;
        }
        let atalho = ui.input(|i| {
            (i.modifiers.command || i.modifiers.ctrl)
                && !i.modifiers.alt
                && i.key_pressed(egui::Key::A)
        });
        if !atalho {
            return;
        }
        let mut estado =
            egui::TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
        estado
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::select_all_str(texto)));
        estado.store(ui.ctx(), resp.id);
        ui.ctx().request_repaint();
    }

    fn autocomplete(&mut self, _ui: &egui::Ui, resp: &egui::Response, tipo: Sugestao) {
        // Chave = título/nome sem acento, artigos e pontuação (para comparar de forma tolerante).
        let chave_de = |s: &str| {
            let t = tokens_relevantes(s).join(" ");
            if t.is_empty() { norm(s) } else { t }
        };
        let (texto, fonte): (String, Vec<(String, String)>) = match tipo {
            Sugestao::Autor => (
                self.filtro_autor.clone(),
                self.autores
                    .keys()
                    .map(|n| (chave_de(n), n.clone()))
                    .collect(),
            ),
            Sugestao::Titulo => {
                if self.titulos_cache.is_none() {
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
                    let cache: Vec<(String, String)> = titulos
                        .into_iter()
                        .map(|t| (chave_de(&t), t))
                        .collect();
                    self.titulos_cache = Some(cache);
                }
                (
                    self.filtro_titulo.clone(),
                    self.titulos_cache.clone().unwrap_or_default(),
                )
            }
        };
        let q = tokens_relevantes(&texto).join(" ");
        if texto.trim().chars().count() < 2 || q.is_empty() {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
            return;
        }
        let manter = resp.has_focus()
            || (self.sugestao_aberta.contains(&tipo) && self.sugestao_hover == Some(tipo));
        if !manter {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
            return;
        }
        self.sugestao_aberta.insert(tipo);

        // Ordena: igual > começa com > alguma palavra começa com > contém.
        // Assim "O Capital" vem antes de "Capitalismo" na busca "capital".
        let mut achados: Vec<(u8, usize, String)> = fonte
            .into_iter()
            .filter_map(|(chave, original)| {
                let pontos = pontuar_sugestao(&chave, &q);
                if pontos == 0 {
                    return None;
                }
                Some((pontos, chave.chars().count(), original))
            })
            .collect();
        achados.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| a.1.cmp(&b.1))
                .then_with(|| a.2.cmp(&b.2))
        });
        let achados: Vec<String> = achados.into_iter().take(60).map(|(_, _, s)| s).collect();
        if achados.is_empty() {
            return;
        }

        let id = egui::Id::unique(tipo as u8);
        let resp_rect = resp.rect;
        let _popup = egui::Area::new(id)
            .order(egui::Order::Foreground)
            .fixed_pos(resp_rect.left_bottom() + egui::vec2(0.0, 4.0))
            .show(&resp.ctx, |ui| {
                ui.set_min_width(resp_rect.width());
                egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(12))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.3)))
                    .inner_margin(egui::Margin::same(6))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 8],
                        blur: 24,
                        spread: 0,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .max_height(300.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for nome in achados {
                                    let resp_item = ui.selectable_label(
                                        false,
                                        egui::RichText::new(&nome).size(13.0).color(self.tema.text_primary),
                                    );
                                    if resp_item.hovered() {
                                        self.sugestao_hover = Some(tipo);
                                    }
                                    if resp_item.clicked() {
                                        match tipo {
                                            Sugestao::Autor => {
                                                self.filtro_autor = nome;
                                                self.filtrar_autor();
                                            }
                                            Sugestao::Titulo => {
                                                self.filtro_titulo = nome;
                                                self.pedir_obras_catalogo();
                                            }
                                        }
                                        self.sugestao_aberta.remove(&tipo);
                                        if self.sugestao_hover == Some(tipo) {
                                            self.sugestao_hover = None;
                                        }
                                        resp.surrender_focus();
                                        ui.close();
                                    }
                                }
                            });
                    });
            });
        if !_popup.response.contains_pointer() && !resp.has_focus() {
            self.sugestao_aberta.remove(&tipo);
            if self.sugestao_hover == Some(tipo) {
                self.sugestao_hover = None;
            }
        }
    }
    
    fn filtrar_autor(&mut self) {
        let termo = self.filtro_autor.trim().to_string();
        if termo.is_empty() { return; }
        if self.autores.is_empty() {
            self.subtitulo = "Carregando autores...".into();
            return;
        }
        let mut candidatos: Vec<String> = self.autores.keys()
            .filter(|a| casa_busca(&termo, a))
            .cloned()
            .collect();
        candidatos.sort_by(|a, b| {
            let ea = (norm(a) == norm(&termo)) as u8;
            let eb = (norm(b) == norm(&termo)) as u8;
            eb.cmp(&ea).then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
        });
        if let Some(primeiro) = candidatos.first().cloned() {
            self.autor_selecionado = Some(primeiro.clone());
            self.titulo_topo = format!("AUTOR: {}", primeiro.to_uppercase());
            self.subtitulo = "Sincronizando...".into();
            self.anos_autor.clear();
            self.filtro_ano.clear();
            let url_autor = self.autores.get(&primeiro).cloned().unwrap_or_default();
            let nomes: Vec<String> = self.autores.iter()
                .filter(|(_, u)| **u == url_autor)
                .map(|(n, _)| n.clone())
                .collect();
            let principal = nome_canonico(&nomes, &url_autor);
            let dict = self.autores.clone();
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let erro = match site::carregar_obras_autor(&principal, &url_autor, &AtomicBool::new(false), &|_| {}, 40) {
                    Ok(_) => None,
                    Err(e) => Some(e.mensagem),
                };
                let obras = db::obras_do_autor(&principal, &dict, None, None);
                let anos = db::anos_do_autor(&principal, &dict);
                let _ = tx.send(Msg::Obras(obras.iter().map(CardObra::de_obra).collect()));
                let _ = tx.send(Msg::Anos(anos));
                if let Some(e) = erro {
                    let _ = tx.send(Msg::Falha(e));
                }
            });
        } else {
            self.subtitulo = format!("Autor '{}' não encontrado", termo);
        }
    }
    
    fn processar_download(&mut self, idx: usize, fmt: &str) {
        if idx >= self.obras.len() { return; }
        let obra = self.obras[idx].clone();
        let fmt = fmt.to_uppercase();
        let tx = self.tx.clone();
        self.atividade = Some((format!("Baixando {}… ({})", obra.titulo, fmt), -1.0));
        std::thread::spawn(move || {
            match works::baixar_obra(&obra.autor, &obra.titulo, &obra.ano, &obra.url, &fmt, None) {
                Ok(_) => {
                    let _ = tx.send(Msg::DownloadOk { fmt });
                }
                Err(e) => {
                    let _ = tx.send(Msg::DownloadFalha(e.to_string()));
                }
            }
        });
    }
    
    fn arquivo_para_kindle(&self, obra: &CardObra) -> Option<PathBuf> {
        let mut mapa = std::collections::HashMap::new();
        for fmt in paths::FORMATOS {
            let p = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, fmt);
            if p.is_file() {
                mapa.insert(fmt.to_string(), p);
            }
        }
        kindle::melhor_arquivo(&mapa)
    }
    fn enviar_kindle(&mut self, idx: usize) {
        let Some(obra) = self.obras.get(idx).cloned() else { return };
        let Some(arquivo) = self.arquivo_para_kindle(&obra) else {
            self.janela_erro = Some("Baixe um arquivo antes de enviar para o Kindle.".into());
            return;
        };
        // Kindle conectado por USB tem prioridade: é instantâneo e não usa SMTP.
        // Só vale para formatos que o leitor abre sem conversão.
        let ext_usb = arquivo
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy().to_lowercase()))
            .unwrap_or_default();
        let mut erro_usb = None;
        if kindle::EXT_USB_NATIVAS.contains(&ext_usb.as_str()) {
            if let Some(docs) = kindle::localizar_kindle_usb() {
                match kindle::copiar_para_kindle_usb(&arquivo, &docs) {
                    Ok(destino) => {
                        self.janela_ok = Some(format!(
                            "“{}” copiado para o Kindle:\n{}",
                            obra.titulo,
                            destino.display()
                        ));
                        self.atualizar_view();
                        return;
                    }
                    Err(e) => erro_usb = Some(e.to_string()),
                }
            }
        }
        if self.k_kindle_email.trim().is_empty()
            || self.k_smtp_email.trim().is_empty()
            || self.k_smtp_senha.is_empty()
            || self.k_servidor.trim().is_empty()
        {
            if let Some(e) = erro_usb {
                self.janela_erro = Some(e);
                return;
            }
            // Abre a configuração; ao salvar, o envio é retomado.
            self.janela_kindle_envio = Some((obra, Some(arquivo)));
            self.janela_kindle = true;
            return;
        }
        let kindle_email = self.k_kindle_email.trim().to_string();
        let remetente = self.k_smtp_email.trim().to_string();
        let senha = self.k_smtp_senha.clone();
        let servidor = self.k_servidor.trim().to_string();
        let porta = self.k_porta;
        let tx = self.tx.clone();
        let nome = arquivo
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| obra.titulo.clone());
        self.atividade = Some((format!("Enviando {} para o Kindle…", nome), -1.0));
        std::thread::spawn(move || {
            match kindle::enviar_por_email(&arquivo, &kindle_email, &remetente, &senha, &servidor, porta, "") {
                Ok(()) => {
                    let _ = tx.send(Msg::Ok(format!("“{}” enviado para o Kindle.", nome)));
                }
                Err(e) => {
                    let _ = tx.send(Msg::Falha(e.to_string()));
                }
            }
        });
    }
    fn abrir_config_kindle(&mut self) { self.janela_kindle = true; }
    fn salvar_config_kindle(&mut self) {
        let mut cfg = carregar_config();
        cfg.insert("kindle_email".into(), serde_json::json!(self.k_kindle_email.trim()));
        cfg.insert("smtp_email".into(), serde_json::json!(self.k_smtp_email.trim()));
        cfg.insert("provedor".into(), serde_json::json!(self.k_provedor));
        cfg.insert("smtp_servidor".into(), serde_json::json!(self.k_servidor.trim()));
        cfg.insert("smtp_porta".into(), serde_json::json!(self.k_porta));
        cfg.insert("lembrar_senha".into(), serde_json::json!(self.k_lembrar));
        salvar_config(&cfg);

        if self.k_lembrar && !self.k_smtp_senha.is_empty() {
            if let Err(e) = credentials::guardar_senha(&self.k_smtp_email, &self.k_smtp_senha) {
                self.janela_erro = Some(e);
            }
        } else if !self.k_lembrar {
            credentials::apagar_senha(&self.k_smtp_email);
        }

        // Se o usuário clicou no botão do Kindle antes de configurar, retoma o envio.
        if let Some((obra, _arquivo)) = self.janela_kindle_envio.take() {
            if let Some(idx) = self.obras.iter().position(|o| {
                o.autor == obra.autor && o.ano == obra.ano && o.titulo == obra.titulo
            }) {
                self.enviar_kindle(idx);
            }
        }
    }
    /// Inicia a sincronização do acervo (ou cancela, se já estiver rodando).
    fn alternar_sync(&mut self) {
        if let Some(parar) = &self.sync_pendente {
            parar.store(true, Ordering::Relaxed);
            self.subtitulo = "Cancelando sincronização…".into();
            return;
        }
        if self.autores.is_empty() {
            self.janela_erro = Some(
                "O índice de autores ainda está carregando. Tente novamente em instantes.".into(),
            );
            return;
        }
        if self.indice_pendente.is_some() {
            self.janela_erro = Some(
                "A indexação rápida está em andamento. Aguarde ou cancele antes de sincronizar.".into(),
            );
            return;
        }
        let parar = Arc::new(AtomicBool::new(false));
        self.sync_pendente = Some(parar.clone());
        self.subtitulo = "Sincronizando acervo…".into();
        let autores = self.autores.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (feitos, total, falhas) = site::sincronizar_tudo(&autores, &parar, &|f, t, nome| {
                let texto = if nome.is_empty() {
                    format!("Sincronizando {f}/{t} autores…")
                } else {
                    format!("Sincronizando {f}/{t}: {nome}")
                };
                let _ = tx.send(Msg::SyncProgresso(texto));
            });
            let _ = tx.send(Msg::SyncFim(feitos, total, falhas));
        });
    }
    /// Indexa rapidamente os títulos do acervo (índices dos autores, eBooks,
    /// dicionário e seções temáticas) sem fazer a sincronização completa.
    fn alternar_indice(&mut self) {
        if let Some(parar) = &self.indice_pendente {
            parar.store(true, Ordering::Relaxed);
            self.subtitulo = "Cancelando indexação…".into();
            return;
        }
        if self.autores.is_empty() {
            self.janela_erro = Some(
                "O índice de autores ainda está carregando. Tente novamente em instantes.".into(),
            );
            return;
        }
        if self.sync_pendente.is_some() {
            self.janela_erro = Some(
                "A sincronização completa está em andamento. Aguarde ou cancele antes de indexar.".into(),
            );
            return;
        }
        let parar = Arc::new(AtomicBool::new(false));
        self.indice_pendente = Some(parar.clone());
        self.subtitulo = "Indexando títulos…".into();
        let autores = self.autores.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let (obras, feitos, total, falhas) = site::indexar_acervo(&autores, &parar, &|f, t, nome| {
                let texto = if nome.is_empty() {
                    format!("Indexando {f}/{t}…")
                } else {
                    format!("Indexando {f}/{t}: {nome}")
                };
                let _ = tx.send(Msg::IndiceProgresso(texto));
            });
            let completo = !parar.load(Ordering::Relaxed) && feitos >= total;
            let _ = tx.send(Msg::IndiceFim {
                obras,
                feitos,
                total,
                falhas,
                completo,
            });
        });
    }
    /// Na primeira execução de cada versão, indexa o acervo em segundo plano
    /// quando o catálogo local ainda é pequeno (instalação nova).
    fn iniciar_indice_auto(&mut self) {
        if self.indice_pendente.is_some() || self.sync_pendente.is_some() {
            return;
        }
        let cfg = carregar_config();
        if get_str(&cfg, "indice_rapido_versao") == env!("CARGO_PKG_VERSION") {
            return;
        }
        if db::contar("SELECT COUNT(*) FROM obras") >= 300 {
            return;
        }
        self.alternar_indice();
    }
    fn pedir_capa(&mut self, obra: &CardObra) {
        let chave = format!("{}|{}|{}", obra.autor, obra.ano, obra.titulo);
        if self.capas.contains_key(&chave) || self.capas_pedidas.contains(&chave) { return; }
        self.capas_pedidas.insert(chave.clone());
        let capa_url = obra.capa_url.clone();
        let autor = obra.autor.clone();
        let titulo = obra.titulo.clone();
        let ano = obra.ano.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let destino = paths::caminho_capa_obra(&autor, &ano, &titulo);
            if let Ok(path) = covers::obter_ou_baixar_capa(&autor, &titulo, &ano, &capa_url, &destino) {
                if let Ok(img) = image::open(&path) {
                    // miniatura leve para a textura do card (a capa em disco fica em alta)
                    let miniatura = img.thumbnail(480, 900).to_rgba8();
                    let size = [miniatura.width() as usize, miniatura.height() as usize];
                    let color_img = egui::ColorImage::from_rgba_unmultiplied(size, &miniatura);
                    let _ = tx.send(Msg::CapaPronta { chave, img: color_img });
                    ctx.request_repaint();
                }
            }
        });
    }
    fn pedir_capas_pagina(&mut self) {
        let start = self.pagina * POR_PAGINA;
        let end = (start + POR_PAGINA).min(self.obras.len());
        if start >= end { return; }
        let pagina: Vec<CardObra> = self.obras[start..end].to_vec();
        for obra in &pagina { self.pedir_capa(obra); }
    }
    fn carregar_config_kindle(&mut self) {
        let cfg = carregar_config();
        self.k_kindle_email = get_str(&cfg, "kindle_email");
        self.k_smtp_email = get_str(&cfg, "smtp_email");
        let provedor = get_str(&cfg, "provedor");
        self.k_provedor = if provedor.is_empty() { "Gmail".into() } else { provedor };
        self.k_servidor = get_str(&cfg, "smtp_servidor");
        if self.k_servidor.is_empty() {
            if let Some((_, srv, porta)) = kindle::presets()
                .into_iter()
                .find(|(nome, _, _)| *nome == self.k_provedor.as_str())
            {
                self.k_servidor = srv.to_string();
                self.k_porta = porta;
            }
        } else {
            self.k_porta = cfg
                .get("smtp_porta")
                .and_then(|v| v.as_u64())
                .unwrap_or(587) as u16;
        }
        self.k_lembrar = get_bool(&cfg, "lembrar_senha", false);
        if !self.k_smtp_email.is_empty() {
            self.k_smtp_senha = credentials::ler_senha(&self.k_smtp_email);
        }
    }

    /// Verifica atualizações. `manual` = true quando o usuário clica no botão;
    /// nesse caso mostramos modais de resultado. A checagem automática fica em silêncio.
    fn buscar_atualizacoes(&mut self, manual: bool) {
        if self.verificando_update {
            return;
        }
        self.verificando_update = true;
        self.update_check_manual = manual;
        if manual {
            self.subtitulo = "Verificando atualizações…".into();
        }
        let repo = self.repo_github.clone();
        self.spawn(move |tx| match updater::buscar(&repo) {
            Ok(r) => { let _ = tx.send(Msg::UpdateResultado(r)); }
            Err(e) => { let _ = tx.send(Msg::UpdateErro(e)); }
        });
    }

    fn baixar_atualizacao(&mut self) {
        let Some(rel) = self.update_disponivel.clone() else { return };
        if self.update_progresso.is_some() || self.update_baixado {
            return;
        }
        let destino = updater::destino_atualizacao();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.update_progresso = Some((0, 0));
        std::thread::spawn(move || {
            let res = updater::baixar(&rel, &destino, &|lido, total| {
                let _ = tx.send(Msg::UpdateProgresso { lido, total });
                ctx.request_repaint();
            });
            match res {
                Ok(()) => { let _ = tx.send(Msg::UpdateBaixado); }
                Err(e) => { let _ = tx.send(Msg::UpdateErro(e)); }
            }
            ctx.request_repaint();
        });
    }

    fn reiniciar_para_atualizar(&mut self, ctx: &egui::Context) {
        if !self.update_baixado {
            return;
        }
        let novo = updater::destino_atualizacao();
        if !novo.exists() {
            self.update_baixado = false;
            self.janela_erro = Some(
                "O arquivo da atualização não foi encontrado ao lado do executável.\n\
                 Baixe novamente e aguarde a barra chegar a 100%."
                    .into(),
            );
            return;
        }
        // Guarda a tag que está sendo aplicada: na próxima abertura main.rs troca
        // o .exe e usa essa tag para não anunciar a mesma versão de novo.
        if let Some(rel) = &self.update_disponivel {
            let mut cfg = carregar_ui_config();
            cfg.insert("update_pendente".into(), serde_json::json!(rel.tag));
            salvar_ui_config(&cfg);
        }
        match updater::aplicar_e_reiniciar(&novo) {
            Ok(()) => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.janela_erro = Some(e);
            }
        }
    }

    /// Bloco de atualização (usado nas Configurações e na janela de aviso).
    fn ui_atualizacao(&mut self, ui: &mut egui::Ui) {
        ui.label(
            egui::RichText::new(format!("Versão atual: v{}", updater::versao_atual()))
                .size(11.0)
                .color(self.tema.text_secondary),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new("Repositório:")
                    .size(11.0)
                    .color(self.tema.text_secondary),
            );
            ui.add(
                egui::TextEdit::singleline(&mut self.repo_github)
                    .hint_text("usuario/repo")
                    .desired_width(190.0)
                    .font(egui::FontId::proportional(11.0)),
            );
        });
        ui.add_space(4.0);
        ui.checkbox(&mut self.update_auto, "Verificar atualizações ao abrir o app");
        ui.add_space(6.0);
        if ui
            .add(self.neon_button(
                if self.verificando_update { "Verificando…" } else { "Verificar atualizações" },
                false,
                false,
            ))
            .clicked()
            && !self.verificando_update
        {
            self.buscar_atualizacoes(true);
        }
        let Some(rel) = self.update_disponivel.clone() else { return };
        ui.add_space(8.0);
        ui.label(
            egui::RichText::new(format!("Nova versão disponível: {}", rel.tag))
                .size(12.0)
                .strong()
                .color(self.tema.neon_magenta),
        );
        let notas = rel.notas.trim();
        if !notas.is_empty() {
            let resumo: String = notas.chars().take(700).collect();
            let resumo = if notas.chars().count() > 700 {
                format!("{resumo}…")
            } else {
                resumo
            };
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(resumo)
                    .size(10.0)
                    .color(self.tema.text_muted),
            );
        }
        ui.add_space(4.0);
        if let Some((lido, total)) = self.update_progresso {
            let frac = if total > 0 {
                (lido as f32 / total as f32).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let texto = if total > 0 {
                format!("{:.1} MB de {:.1} MB", lido as f32 / 1e6, total as f32 / 1e6)
            } else {
                format!("{:.1} MB", lido as f32 / 1e6)
            };
            ui.add(
                egui::ProgressBar::new(frac)
                    .text(texto)
                    .desired_height(18.0)
                    .fill(self.tema.neon_cyan),
            );
            ui.label(
                egui::RichText::new("Baixando a atualização… o app não precisa do navegador.")
                    .size(10.0)
                    .color(self.tema.text_muted),
            );
        } else if self.update_baixado {
            ui.label(
                egui::RichText::new("Atualização baixada e pronta para aplicar.")
                    .size(11.0)
                    .color(self.tema.neon_green),
            );
            ui.add_space(4.0);
            if ui
                .add(self.neon_button("Reiniciar e atualizar", true, false))
                .clicked()
            {
                self.reiniciar_para_atualizar(ui.ctx());
            }
        } else if ui
            .add(self.neon_button("Baixar e atualizar", true, false))
            .clicked()
        {
            self.baixar_atualizacao();
        }
        ui.add_space(4.0);
        if ui
            .add(self.neon_button("Abrir página da release", false, false))
            .clicked()
        {
            let _ = open::that(&rel.url);
        }
    }
}

// ------------------------------------------------------------------ NEON VISUALS
fn aplicar_visuals(ctx: &egui::Context, tema: &Tema) {
    let mut v = egui::Visuals::dark();
    
    v.panel_fill = tema.bg_base;
    v.window_fill = tema.bg_elevated;
    v.extreme_bg_color = tema.bg_deep;
    
    v.widgets.noninteractive.bg_fill = tema.bg_elevated;
    v.widgets.noninteractive.fg_stroke.color = tema.text_primary;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(10);
    
    v.widgets.inactive.bg_fill = tema.bg_elevated;
    v.widgets.inactive.fg_stroke.color = tema.text_primary;
    v.widgets.inactive.corner_radius = egui::CornerRadius::same(10);
    v.widgets.inactive.expansion = 0.0;
    
    v.widgets.hovered.bg_fill = tema.bg_glass;
    v.widgets.hovered.fg_stroke.color = tema.neon_cyan;
    v.widgets.hovered.corner_radius = egui::CornerRadius::same(10);
    v.widgets.hovered.expansion = 1.0;
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, tema.neon_cyan.gamma_multiply(0.5));
    
    v.widgets.active.bg_fill = tema.neon_cyan.gamma_multiply(0.2);
    v.widgets.active.fg_stroke.color = tema.bg_deep;
    v.widgets.active.corner_radius = egui::CornerRadius::same(10);
    v.widgets.active.bg_stroke = egui::Stroke::new(1.0, tema.neon_cyan);
    
    // Seleção bem visível (o destaque padrão era quase invisível no tema escuro).
    v.selection.bg_fill = tema.neon_cyan.gamma_multiply(0.38);
    v.selection.stroke.color = egui::Color32::WHITE;
    v.selection.stroke.width = 1.0;
    
    v.window_shadow = egui::epaint::Shadow {
        color: tema.neon_cyan.gamma_multiply(0.1),
        offset: [0, 4],
        blur: 32,
        spread: 0,
    };
    v.popup_shadow = v.window_shadow;
    
    ctx.set_visuals(v);
    
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.text_styles = [
        (egui::TextStyle::Heading, egui::FontId::new(28.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Body, egui::FontId::new(14.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Monospace, egui::FontId::new(13.0, egui::FontFamily::Monospace)),
        (egui::TextStyle::Button, egui::FontId::new(14.0, egui::FontFamily::Proportional)),
        (egui::TextStyle::Small, egui::FontId::new(11.0, egui::FontFamily::Proportional)),
    ].into();
    style.spacing.item_spacing = egui::vec2(10.0, 8.0);
    style.spacing.button_padding = egui::vec2(16.0, 10.0);
    style.spacing.combo_width = 180.0;
    ctx.set_style_of(egui::Theme::Dark, style);
}

// ------------------------------------------------------------------ NEON BACKGROUND RENDERING
impl MiaApp {
    fn draw_neon_background(&mut self, ctx: &egui::Context, rect: egui::Rect, dt: f32) {
        if self.tema.animate_bg {
            self.bg_time += dt as f64;
            self.bg_grid_offset += dt * 6.0;
            if self.bg_grid_offset > 90.0 {
                self.bg_grid_offset = 0.0;
            }
        }

        let t = self.bg_time as f32;
        let intensity = self.tema.neon_intensity.clamp(0.0, 1.0);
        let accent = self.tema.neon_cyan;
        let gold = self.tema.neon_magenta;
        let cream = self.tema.text_primary;

        let painter = ctx.layer_painter(egui::LayerId::background());

        // 1. Base: gradiente quente (tinta preta sobre papel velho)
        let base_topo = self.tema.bg_deep;
        let base_baixo = self.tema.bg_base.lerp_to_gamma(accent, 0.02);
        gradiente_vertical(&painter, rect, base_topo, base_baixo);

        // 2. Grade de impressão (desliza muito devagar)
        let spacing = 90.0;
        let grid_color = cream.gamma_multiply(0.012 + 0.010 * intensity);
        let off = self.bg_grid_offset;
        let w = rect.width();
        let h = rect.height();

        for i in 0..=(w / spacing) as i32 + 1 {
            let x = rect.left() + i as f32 * spacing - off;
            painter.line_segment(
                [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                egui::Stroke::new(1.0, grid_color),
            );
        }
        for j in 0..=(h / spacing) as i32 + 1 {
            let y = rect.top() + j as f32 * spacing - off;
            painter.line_segment(
                [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                egui::Stroke::new(1.0, grid_color),
            );
        }

        // 3. Composição construtivista (geometria de cartaz)
        // Arco vermelho no canto superior direito.
        let arco = egui::pos2(rect.right() - rect.width() * 0.02, rect.top() - h * 0.06);
        let raio = h * 0.55;
        painter.circle_filled(arco, raio, accent.gamma_multiply(0.020));
        painter.circle_stroke(arco, raio, egui::Stroke::new(1.5, accent.gamma_multiply(0.11)));
        painter.circle_stroke(arco, raio * 0.72, egui::Stroke::new(1.0, cream.gamma_multiply(0.05)));

        // Cunha diagonal (respira lentamente).
        let osc = if self.tema.animate_bg {
            (t * 0.25).sin() * 8.0
        } else {
            0.0
        };
        painter.add(egui::Shape::convex_polygon(
            vec![
                egui::pos2(rect.right(), rect.top()),
                egui::pos2(rect.right(), rect.top() + h * 0.26 + osc),
                egui::pos2(rect.right() - rect.width() * 0.16, rect.top()),
            ],
            accent.gamma_multiply(0.065),
            egui::Stroke::NONE,
        ));

        // Barras verticais no canto inferior esquerdo.
        let bw = 14.0;
        let bx = rect.left() + 18.0;
        for (i, frac) in [0.12f32, 0.20, 0.07].iter().enumerate() {
            let bh = h * frac;
            let bar = egui::Rect::from_min_size(
                egui::pos2(bx + i as f32 * (bw + 8.0), rect.bottom() - bh),
                egui::vec2(bw, bh),
            );
            painter.rect_filled(
                bar,
                1.0,
                if i == 1 {
                    accent.gamma_multiply(0.10)
                } else {
                    cream.gamma_multiply(0.045)
                },
            );
        }

        // Círculo creme vazado no canto inferior direito.
        let canto = egui::pos2(rect.right() - rect.width() * 0.05, rect.bottom() + h * 0.10);
        painter.circle_stroke(canto, h * 0.30, egui::Stroke::new(1.0, cream.gamma_multiply(0.05)));

        // 4. Faixas de luz lentas (poeira em suspensão)
        for line in &mut self.bg_lines {
            if self.tema.animate_bg {
                line.x += line.angle.cos() * line.speed * dt * 18.0;
                line.y += line.angle.sin() * line.speed * dt * 18.0;

                if line.x < rect.left() - 220.0 { line.x = rect.right() + 220.0; }
                if line.x > rect.right() + 220.0 { line.x = rect.left() - 220.0; }
                if line.y < rect.top() - 220.0 { line.y = rect.bottom() + 220.0; }
                if line.y > rect.bottom() + 220.0 { line.y = rect.top() - 220.0; }
            }

            let end_x = line.x + line.angle.cos() * line.length;
            let end_y = line.y + line.angle.sin() * line.length;
            let pulse = (t * 1.3 + line.x * 0.01).sin() * 0.5 + 0.5;
            let alpha = (line.alpha * (0.55 + 0.45 * pulse) * intensity * 0.8).clamp(0.0, 1.0);

            painter.line_segment(
                [egui::pos2(line.x, line.y), egui::pos2(end_x, end_y)],
                egui::Stroke::new(2.0, line.color.gamma_multiply(alpha)),
            );
            painter.line_segment(
                [egui::pos2(line.x, line.y), egui::pos2(end_x, end_y)],
                egui::Stroke::new(7.0, line.color.gamma_multiply(alpha * 0.25)),
            );
        }

        // 5. Feixe de luz diagonal atravessando a tela.
        if self.tema.animate_bg {
            let fase = ((t * 0.022) % 1.7) - 0.35;
            let feixe_x = rect.left() + fase * rect.width();
            let brilho = 0.030 + 0.012 * ((t * 0.4).sin() * 0.5 + 0.5);
            feixe_diagonal(
                &painter,
                rect,
                feixe_x,
                rect.width() * 0.14,
                cream.gamma_multiply(brilho * intensity.max(0.2)),
                0.35,
            );

            let fase2 = (((t * 0.013) + 0.55) % 1.9) - 0.45;
            feixe_diagonal(
                &painter,
                rect,
                rect.left() + fase2 * rect.width(),
                rect.width() * 0.08,
                gold.gamma_multiply(0.018 * intensity.max(0.2)),
                -0.28,
            );
        }

        // 6. Pulso central muito discreto (calor da lâmpada).
        let pulso = (t * 0.7).sin() * 0.5 + 0.5;
        painter.circle_filled(
            rect.center(),
            240.0 + 30.0 * pulso,
            accent.gamma_multiply(0.004 + 0.003 * pulso),
        );

        if self.tema.animate_bg {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

// ------------------------------------------------------------------ ATMOSFERA / HELPERS DE PINTURA

fn gradiente_vertical(
    painter: &egui::Painter,
    rect: egui::Rect,
    topo: egui::Color32,
    baixo: egui::Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), topo);
    mesh.colored_vertex(rect.right_top(), topo);
    mesh.colored_vertex(rect.right_bottom(), baixo);
    mesh.colored_vertex(rect.left_bottom(), baixo);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Quadrilátero com uma cor por canto (gradiente em qualquer direção).
fn gradiente_quad(
    painter: &egui::Painter,
    rect: egui::Rect,
    tl: egui::Color32,
    tr: egui::Color32,
    br: egui::Color32,
    bl: egui::Color32,
) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), tl);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), br);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    painter.add(egui::Shape::mesh(mesh));
}

/// Feixe de luz inclinado, com as bordas suaves.
fn feixe_diagonal(
    painter: &egui::Painter,
    rect: egui::Rect,
    x: f32,
    largura: f32,
    cor: egui::Color32,
    inclinacao: f32,
) {
    let dy = rect.height() * inclinacao;
    let x0 = x;
    let x1 = x + largura * 0.42;
    let x2 = x + largura;
    let vazio = egui::Color32::TRANSPARENT;

    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(egui::pos2(x0, rect.top()), vazio);
    mesh.colored_vertex(egui::pos2(x1, rect.top()), cor);
    mesh.colored_vertex(egui::pos2(x2, rect.top()), vazio);
    mesh.colored_vertex(egui::pos2(x0 + dy, rect.bottom()), vazio);
    mesh.colored_vertex(egui::pos2(x1 + dy, rect.bottom()), cor);
    mesh.colored_vertex(egui::pos2(x2 + dy, rect.bottom()), vazio);
    // metade esquerda
    mesh.add_triangle(0, 1, 4);
    mesh.add_triangle(0, 4, 3);
    // metade direita
    mesh.add_triangle(1, 2, 5);
    mesh.add_triangle(1, 5, 4);
    painter.add(egui::Shape::mesh(mesh));
}

/// Vinheta de filme: escurece as quatro bordas da tela.
fn vinheta(painter: &egui::Painter, rect: egui::Rect, forca: u8) {
    let preto = egui::Color32::from_black_alpha(forca);
    let vazio = egui::Color32::TRANSPARENT;
    let h = (rect.height() * 0.22).min(230.0);
    let w = (rect.width() * 0.10).min(250.0);

    gradiente_quad(
        painter,
        egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), rect.top() + h)),
        preto, preto, vazio, vazio,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - h), rect.right_bottom()),
        vazio, vazio, preto, preto,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + w, rect.bottom())),
        preto, vazio, vazio, preto,
    );
    gradiente_quad(
        painter,
        egui::Rect::from_min_max(egui::pos2(rect.right() - w, rect.top()), rect.right_bottom()),
        vazio, preto, preto, vazio,
    );
}

/// Marca "MIA" em bloco vermelho recortado, estilo cartaz construtivista.
fn pintar_marca(ui: &mut egui::Ui, tema: &Tema, w: f32, h: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::hover());
    let p = ui.painter();
    let corte = h * 0.26;

    // Halo quente atrás do bloco.
    p.rect_filled(
        rect.expand(3.0),
        egui::CornerRadius::same(3),
        tema.neon_cyan.gamma_multiply(0.14),
    );

    // Bloco com o canto inferior direito recortado.
    p.add(egui::Shape::convex_polygon(
        vec![
            rect.left_top(),
            rect.right_top(),
            egui::pos2(rect.right(), rect.bottom() - corte),
            egui::pos2(rect.right() - corte, rect.bottom()),
            rect.left_bottom(),
        ],
        tema.neon_cyan,
        egui::Stroke::NONE,
    ));

    // Fio creme no topo (impressão).
    p.rect_filled(
        egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.top() + 3.0),
            egui::vec2(rect.width() - 10.0, 1.5),
        ),
        0.0,
        tema.creme.gamma_multiply(0.55),
    );

    p.text(
        egui::pos2(rect.center().x, rect.center().y + 1.0),
        egui::Align2::CENTER_CENTER,
        "MIA",
        egui::FontId::proportional(h * 0.52),
        tema.creme,
    );

    resp
}


/// Detalhes sobre a capa: moldura, cantoneiras, brilho e véu com autor/ano.
fn pintar_capa_detalhes(
    ui: &egui::Ui,
    rect: egui::Rect,
    h: f32,
    t: f32,
    tema: &Tema,
    autor: &str,
    ano: &str,
) {
    let p = ui.painter().with_clip_rect(rect);

    // Moldura interna fina (o "passe-partout" do cartaz).
    p.rect_stroke(
        rect.shrink(0.5),
        1.0,
        egui::Stroke::new(1.0, tema.text_primary.gamma_multiply(0.05 + 0.12 * h)),
        egui::StrokeKind::Inside,
    );

    // Cantoneiras de registro.
    let len = 10.0;
    let cor = tema.text_primary.gamma_multiply(0.10 + 0.45 * h);
    let st = egui::Stroke::new(1.0, cor);
    let r = rect.shrink(5.0);
    p.line_segment([r.left_top(), egui::pos2(r.left() + len, r.top())], st);
    p.line_segment([r.left_top(), egui::pos2(r.left(), r.top() + len)], st);
    p.line_segment([r.right_bottom(), egui::pos2(r.right() - len, r.bottom())], st);
    p.line_segment([r.right_bottom(), egui::pos2(r.right(), r.bottom() - len)], st);

    if h <= 0.01 {
        return;
    }

    // Brilho diagonal correndo pela capa.
    let ciclo = (t * 0.5) % 1.0;
    let x = rect.left() - rect.width() * 0.7 + ciclo * rect.width() * 2.4;
    feixe_diagonal(
        &p,
        rect,
        x,
        rect.width() * 0.38,
        tema.text_primary.gamma_multiply(0.20 * h),
        0.22,
    );

    // Véu inferior com autor e ano.
    let alto = rect.height() * 0.34;
    let preto = egui::Color32::from_black_alpha((150.0 * h) as u8);
    gradiente_quad(
        &p,
        egui::Rect::from_min_max(
            egui::pos2(rect.left(), rect.bottom() - alto),
            rect.right_bottom(),
        ),
        egui::Color32::TRANSPARENT,
        egui::Color32::TRANSPARENT,
        preto,
        preto,
    );

    let autor_curto = if autor.chars().count() > 26 {
        format!("{}…", autor.chars().take(25).collect::<String>())
    } else {
        autor.to_string()
    };
    p.text(
        egui::pos2(rect.left() + 8.0, rect.bottom() - 7.0),
        egui::Align2::LEFT_BOTTOM,
        autor_curto,
        egui::FontId::proportional(9.0),
        tema.text_primary.gamma_multiply(h),
    );
    p.text(
        egui::pos2(rect.right() - 8.0, rect.bottom() - 7.0),
        egui::Align2::RIGHT_BOTTOM,
        ano,
        egui::FontId::proportional(9.0),
        tema.text_primary.gamma_multiply(0.75 * h),
    );
}

/// Emblema geométrico do estado vazio.
fn pintar_emblema(painter: &egui::Painter, rect: egui::Rect, tema: &Tema) {
    let c = rect.center();
    let r = rect.height() * 0.38;

    painter.circle_filled(c, r * 0.62, tema.neon_cyan.gamma_multiply(0.10));
    painter.circle_stroke(c, r, egui::Stroke::new(1.5, tema.neon_cyan.gamma_multiply(0.65)));

    for i in 0..3 {
        let off = (i as f32 - 1.0) * 12.0;
        painter.line_segment(
            [
                egui::pos2(c.x - 34.0 + off, c.y + 26.0),
                egui::pos2(c.x + 34.0 + off, c.y - 26.0),
            ],
            egui::Stroke::new(3.0, tema.text_primary.gamma_multiply(0.16)),
        );
    }

    // Losango vermelho no topo do emblema.
    painter.add(egui::Shape::convex_polygon(
        vec![
            egui::pos2(c.x, c.y - r - 12.0),
            egui::pos2(c.x + 7.0, c.y - r),
            egui::pos2(c.x, c.y - r + 12.0),
            egui::pos2(c.x - 7.0, c.y - r),
        ],
        tema.neon_cyan,
        egui::Stroke::NONE,
    ));
}

// ------------------------------------------------------------------ ÍCONES VETORIAIS

#[derive(Clone, Copy)]
enum Icone {
    Catalogo,
    Downloads,
    Sincronizar,
    Indexar,
    Kindle,
    Config,
}

/// Ícones desenhados em linha: ficam nítidos e monocromáticos no tema.
fn pintar_icone(painter: &egui::Painter, rect: egui::Rect, icone: Icone, cor: egui::Color32) {
    let st = egui::Stroke::new(1.4, cor);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();

    match icone {
        Icone::Catalogo => {
            for i in 0..3 {
                let y = rect.top() + h * (0.26 + i as f32 * 0.24);
                painter.line_segment(
                    [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                    st,
                );
                painter.circle_filled(egui::pos2(rect.left() + 0.5, y), 1.3, cor);
            }
        }
        Icone::Downloads => {
            let cx = c.x;
            painter.line_segment(
                [egui::pos2(cx, rect.top()), egui::pos2(cx, rect.top() + h * 0.52)],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(cx - w * 0.20, rect.top() + h * 0.34),
                    egui::pos2(cx, rect.top() + h * 0.56),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(cx + w * 0.20, rect.top() + h * 0.34),
                    egui::pos2(cx, rect.top() + h * 0.56),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left(), rect.top() + h * 0.70),
                    egui::pos2(rect.left(), rect.bottom()),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.left(), rect.bottom()),
                    egui::pos2(rect.right(), rect.bottom()),
                ],
                st,
            );
            painter.line_segment(
                [
                    egui::pos2(rect.right(), rect.top() + h * 0.70),
                    egui::pos2(rect.right(), rect.bottom()),
                ],
                st,
            );
        }
        Icone::Sincronizar => {
            let r = w * 0.34;
            painter.circle_stroke(c, r, st);
            let ang = -0.9f32;
            let px = c.x + r * ang.cos();
            let py = c.y + r * ang.sin();
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(px, py - 4.0),
                    egui::pos2(px + 5.0, py),
                    egui::pos2(px, py + 4.0),
                ],
                cor,
                egui::Stroke::NONE,
            ));
        }
        Icone::Indexar => {
            for i in 0..3 {
                let y = rect.top() + h * (0.24 + i as f32 * 0.27);
                painter.line_segment(
                    [
                        egui::pos2(rect.left(), y),
                        egui::pos2(rect.left() + w * 0.62, y),
                    ],
                    st,
                );
            }
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(rect.right(), c.y),
                    egui::pos2(rect.right() - w * 0.16, c.y - h * 0.15),
                    egui::pos2(rect.right() - w * 0.32, c.y),
                    egui::pos2(rect.right() - w * 0.16, c.y + h * 0.15),
                ],
                cor,
                egui::Stroke::NONE,
            ));
        }
        Icone::Kindle => {
            let r = rect.shrink(w * 0.04);
            painter.rect_stroke(r, 2.0, st, egui::StrokeKind::Inside);
            painter.line_segment(
                [r.left_top(), egui::pos2(r.center().x, r.center().y + h * 0.08)],
                st,
            );
            painter.line_segment(
                [r.right_top(), egui::pos2(r.center().x, r.center().y + h * 0.08)],
                st,
            );
        }
        Icone::Config => {
            painter.circle_stroke(c, w * 0.20, st);
            painter.circle_filled(c, w * 0.065, cor);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                painter.line_segment(
                    [
                        egui::pos2(c.x + w * 0.28 * a.cos(), c.y + w * 0.28 * a.sin()),
                        egui::pos2(c.x + w * 0.40 * a.cos(), c.y + w * 0.40 * a.sin()),
                    ],
                    st,
                );
            }
        }
    }
}

fn linha_nav(
    ui: &mut egui::Ui,
    icone: Icone,
    titulo: &str,
    ativo: bool,
    tema: &Tema,
) -> egui::Response {
    let largura = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(largura, 42.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();

    if ativo {
        p.rect_filled(rect, egui::CornerRadius::same(9), tema.neon_cyan);
        p.rect_stroke(
            rect.expand(2.0),
            egui::CornerRadius::same(11),
            egui::Stroke::new(1.0, tema.neon_cyan.gamma_multiply(0.22)),
            egui::StrokeKind::Outside,
        );
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 9.0),
                egui::vec2(3.0, rect.height() - 18.0),
            ),
            2.0,
            tema.creme,
        );
    } else if resp.hovered() {
        p.rect_filled(
            rect,
            egui::CornerRadius::same(9),
            tema.bg_glass.gamma_multiply(0.55),
        );
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 9.0),
                egui::vec2(2.0, rect.height() - 18.0),
            ),
            1.0,
            tema.neon_cyan.gamma_multiply(0.55),
        );
    }

    let cor = if ativo { tema.creme } else { tema.text_secondary };
    let ir = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::vec2(15.0, 15.0),
    );
    pintar_icone(p, ir, icone, cor);
    p.text(
        egui::pos2(rect.left() + 40.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        titulo,
        egui::FontId::proportional(13.5),
        cor,
    );

    resp
}

fn linha_acao(
    ui: &mut egui::Ui,
    icone: Icone,
    titulo: &str,
    tema: &Tema,
) -> egui::Response {
    let largura = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(largura, 36.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();

    p.rect_filled(
        rect,
        egui::CornerRadius::same(8),
        if resp.hovered() {
            tema.bg_glass.gamma_multiply(0.55)
        } else {
            egui::Color32::TRANSPARENT
        },
    );
    p.rect_stroke(
        rect,
        egui::CornerRadius::same(8),
        egui::Stroke::new(1.0, tema.text_primary.gamma_multiply(0.08)),
        egui::StrokeKind::Inside,
    );
    if resp.hovered() {
        p.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(rect.left() + 1.0, rect.top() + 8.0),
                egui::vec2(2.0, rect.height() - 16.0),
            ),
            1.0,
            tema.neon_cyan.gamma_multiply(0.7),
        );
    }

    let ir = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        egui::vec2(14.0, 14.0),
    );
    pintar_icone(p, ir, icone, tema.text_secondary);
    p.text(
        egui::pos2(rect.left() + 38.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        titulo,
        egui::FontId::proportional(12.5),
        tema.text_secondary,
    );

    resp
}

// ------------------------------------------------------------------ UI COMPONENTS
impl MiaApp {
    /// Vinheta pintada por cima de tudo (profundidade de filme).
    fn overlay_atmosfera(&self, ctx: &egui::Context) {
        let rect = ctx.viewport_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("mia_atmosfera"),
        ));

        vinheta(&painter, rect, 46);
    }

    fn neon_card_frame(&self, hover: f32, selected: bool) -> egui::Frame {
        let h = hover.clamp(0.0, 1.0);
        let mut frame = egui::Frame::NONE
            .fill(self.tema.bg_elevated.lerp_to_gamma(self.tema.bg_glass, 0.45 * h))
            .corner_radius(egui::CornerRadius::same(13))
            // Padding interno real: a capa fica dentro da moldura (não cobre
            // os cantos arredondados nem vaza para fora do contorno).
            .inner_margin(egui::Margin::same(6))
            .shadow(egui::epaint::Shadow {
                color: self.tema.neon_cyan.gamma_multiply(0.04 + 0.18 * h),
                offset: [0, (3.0 + 7.0 * h) as i8],
                blur: (14.0 + 22.0 * h) as u8,
                spread: 0,
            });

        if h > 0.01 {
            frame = frame.stroke(egui::Stroke::new(
                1.0 + h,
                self.tema.neon_cyan.gamma_multiply(0.25 + 0.5 * h),
            ));
        } else if selected {
            frame = frame.stroke(egui::Stroke::new(
                1.0,
                self.tema.neon_magenta.gamma_multiply(0.5),
            ));
        } else {
            frame = frame.stroke(egui::Stroke::new(
                1.0,
                self.tema.text_primary.gamma_multiply(0.05),
            ));
        }
        frame
    }
    
    fn neon_button(&self, text: &str, primary: bool, small: bool) -> egui::Button<'_> {
        let btn = egui::Button::new(
            egui::RichText::new(text)
                .size(if small { 12.0 } else { 13.0 })
                .strong()
                .color(if primary { self.tema.bg_deep } else { self.tema.text_primary })
        )
        .corner_radius(egui::CornerRadius::same(8))
        .min_size(egui::vec2(if small { 80.0 } else { 100.0 }, if small { 32.0 } else { 38.0 }));
        
        if primary {
            btn.fill(self.tema.neon_cyan)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan))
        } else {
            btn.fill(egui::Color32::TRANSPARENT)
                .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.4)))
        }
    }
    
    fn card_ui(&mut self, ui: &mut egui::Ui, idx: usize, card_w: f32) {
        let obra = match self.obras.get(idx) { Some(o) => o.clone(), None => return };
        self.pedir_capa(&obra);
        let chave = format!("{}|{}|{}", obra.autor, obra.ano, obra.titulo);
        let fmt_atual = obra.fmt.clone().unwrap_or_else(|| self.formato.clone());

        let tem_kindle = self.arquivo_para_kindle(&obra).is_some();
        // Padding interno do card (o mesmo do `neon_card_frame`). A capa é
        // dimensionada dentro dessa área, então nunca cobre a moldura.
        let pad = 6.0;
        let inner_w = (card_w - pad * 2.0).max(1.0);
        let capa_h = inner_w * (covers::CAPA_H as f32 / covers::CAPA_W as f32);
        let bar_h = if tem_kindle { 44.0 } else { 0.0 };
        let card_h = capa_h + bar_h + pad * 2.0;
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(card_w, card_h), egui::Sense::hover());
        // Hover do card inteiro: o `resp` sozinho só detecta a moldura, porque
        // a capa é um widget filho (Sense::click) e fica por cima no hit-test.
        let hovered = ui.rect_contains_pointer(rect);
        let h = ui.ctx().animate_bool_with_time(resp.id, hovered, 0.16);
        let frame = self.neon_card_frame(h, false);
        let mut card_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        #[derive(Clone)]
        enum AcaoCard {
            Formato(String, bool),
            Converter(String),
            Kindle,
        }
        let mut acao: Option<AcaoCard> = None;

        frame.show(&mut card_ui, |ui| {
            ui.set_min_size(egui::vec2(inner_w, capa_h + bar_h));
            ui.set_max_size(egui::vec2(inner_w, capa_h + bar_h));
            ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);

            // ---- CAPA ----
            // A capa ocupa exatamente a área interna do card (já com o padding
            // do frame), ficando totalmente dentro do contorno arredondado.
            let (capa_rect, capa_resp) = ui.allocate_exact_size(
                egui::vec2(inner_w, capa_h),
                egui::Sense::click(),
            );

            if let Some(tex) = self.capas.get(&chave) {
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), capa_rect, uv, egui::Color32::WHITE);
            } else {
                // Enquanto a capa é gerada: título no centro, autor/ano nos cantos
                ui.painter().rect_filled(capa_rect, 0.0, self.tema.bg_base);
                let titulo_curto = if obra.titulo.chars().count() > 46 {
                    format!("{}…", obra.titulo.chars().take(43).collect::<String>())
                } else {
                    obra.titulo.clone()
                };
                ui.painter().text(
                    capa_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    &titulo_curto,
                    egui::FontId::proportional((card_w * 0.055).clamp(11.0, 18.0)),
                    self.tema.text_primary,
                );
                ui.painter().text(
                    egui::pos2(capa_rect.left() + 10.0, capa_rect.bottom() - 10.0),
                    egui::Align2::LEFT_BOTTOM,
                    &obra.autor,
                    egui::FontId::proportional(10.0),
                    self.tema.text_secondary,
                );
                ui.painter().text(
                    egui::pos2(capa_rect.right() - 10.0, capa_rect.bottom() - 10.0),
                    egui::Align2::RIGHT_BOTTOM,
                    &obra.ano,
                    egui::FontId::proportional(10.0),
                    self.tema.text_secondary,
                );
                if self.capas_pedidas.contains(&chave) {
                    ui.painter().text(
                        egui::pos2(capa_rect.center().x, capa_rect.top() + 12.0),
                        egui::Align2::CENTER_TOP,
                        "gerando capa…",
                        egui::FontId::proportional(9.0),
                        self.tema.text_dim,
                    );
                }
            }

            // Moldura de impressão, cantoneiras e brilho de hover sobre a capa.
            pintar_capa_detalhes(
                ui,
                capa_rect,
                h,
                self.bg_time as f32,
                &self.tema,
                &obra.autor,
                &obra.ano,
            );

            // Hover: apenas o cursor indica que a capa é clicável
            if capa_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            // Menu de contexto: baixar/converter em outro formato.
            if obra.caminho_local.is_some() || tem_kindle || !obra.url.is_empty() {
                capa_resp.context_menu(|ui| {
                    ui.label(
                        egui::RichText::new("Baixar ou converter como")
                            .size(11.0)
                            .color(self.tema.text_secondary),
                    );
                    for fmt in crate::converter::FORMATOS {
                        if ui.button(fmt).clicked() {
                            acao = Some(AcaoCard::Converter(fmt.to_string()));
                            ui.close();
                        }
                    }
                });
            }

            // Badge do formato atual (canto superior direito)
            let badge_rect = egui::Rect::from_min_size(
                capa_rect.right_top() + egui::vec2(-12.0, 12.0) - egui::vec2(56.0, 0.0),
                egui::vec2(56.0, 24.0),
            );
            ui.painter().rect_filled(badge_rect, 8.0, self.tema.neon_cyan.gamma_multiply(0.9));
            ui.painter().text(
                badge_rect.center(),
                egui::Align2::CENTER_CENTER,
                &fmt_atual,
                egui::FontId::new(9.0, egui::FontFamily::Proportional),
                self.tema.bg_deep,
            );

            if capa_resp.clicked() {
                let existe = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, &fmt_atual).exists();
                acao = Some(AcaoCard::Formato(fmt_atual.clone(), existe));
            }

            // ---- BARRA INFERIOR (somente baixados): enviar para o Kindle ----
            if tem_kindle {
                let (bar_rect, _) = ui.allocate_exact_size(
                    egui::vec2(inner_w, bar_h),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(bar_rect, 0.0, self.tema.bg_base);
                ui.painter().hline(
                    bar_rect.left()..=bar_rect.right(),
                    bar_rect.top(),
                    egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.22)),
                );

                let btn_k = bar_rect.shrink2(egui::vec2(8.0, 6.0));
                let resp_k = ui
                    .interact(
                        btn_k,
                        ui.make_persistent_id(("kindle", idx, &chave)),
                        egui::Sense::click(),
                    )
                    .on_hover_text("Enviar para o Kindle");
                if resp_k.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let p = ui.painter();
                let fundo = if resp_k.hovered() {
                    egui::Color32::from_rgb(0x2A, 0x3B, 0x52)
                } else {
                    egui::Color32::from_rgb(0x1B, 0x24, 0x31)
                };
                p.rect_filled(btn_k, 6.0, fundo);
                p.rect_stroke(
                    btn_k,
                    6.0,
                    egui::Stroke::new(1.0, egui::Color32::from_rgb(0x4A, 0x5A, 0x74)),
                    egui::StrokeKind::Inside,
                );
                // Ícone de leitor Kindle
                let dev = egui::Rect::from_center_size(
                    egui::pos2(btn_k.left() + 20.0, btn_k.center().y),
                    egui::vec2(15.0, 21.0),
                );
                p.rect_filled(dev, 2.5, egui::Color32::from_rgb(0xE6, 0xE6, 0xE6));
                p.rect_filled(
                    dev.shrink2(egui::vec2(2.0, 3.5)),
                    1.0,
                    egui::Color32::from_rgb(0x9A, 0x9A, 0xA5),
                );
                // Wordmark "kindle"
                p.text(
                    egui::pos2(btn_k.left() + 34.0, btn_k.center().y),
                    egui::Align2::LEFT_CENTER,
                    "kindle",
                    egui::FontId::new(15.0, egui::FontFamily::Proportional),
                    egui::Color32::from_rgb(0xE8, 0xEA, 0xED),
                );
                p.text(
                    egui::pos2(btn_k.right() - 10.0, btn_k.center().y),
                    egui::Align2::RIGHT_CENTER,
                    "enviar →",
                    egui::FontId::proportional(9.5),
                    egui::Color32::from_rgb(0xFF, 0xB8, 0x00),
                );
                if resp_k.clicked() {
                    acao = Some(AcaoCard::Kindle);
                }
            }
        });

        match acao {
            Some(AcaoCard::Formato(fmt, abrir)) => {
                if abrir {
                    let caminho = paths::caminho_obra(&obra.autor, &obra.ano, &obra.titulo, &fmt);
                    let _ = open::that(caminho);
                } else {
                    self.processar_download(idx, &fmt);
                }
            }
            Some(AcaoCard::Converter(fmt)) => self.converter_card(idx, fmt),
            Some(AcaoCard::Kindle) => self.enviar_kindle(idx),
            None => {}
        }
    }

    fn converter_card(&mut self, idx: usize, fmt: String) {
        let Some(obra) = self.obras.get(idx).cloned() else { return };
        let local = works::ObraLocal {
            autor: obra.autor.clone(),
            titulo: obra.titulo.clone(),
            ano: obra.ano.clone(),
            url: obra.url.clone(),
            arquivo: self.arquivo_para_kindle(&obra),
        };
        let tx = self.tx.clone();
        self.atividade = Some((format!("Baixando “{}” em {fmt}…", obra.titulo), -1.0));
        std::thread::spawn(move || {
            match works::converter_obra_local(&local, &fmt) {
                Ok(_) => { let _ = tx.send(Msg::DownloadOk { fmt }); }
                Err(e) => { let _ = tx.send(Msg::DownloadFalha(e.to_string())); }
            }
        });
    }

    fn janelas(&mut self, ctx: &egui::Context) {
        // Error modal
        if let Some(msg) = self.janela_erro.clone() {
            let mut open = true;
            egui::Window::new("⚠")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_magenta))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_magenta.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("⚠").size(40.0).color(self.tema.neon_magenta));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(&msg).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 40.0))
                        ).clicked() {
                            self.janela_erro = None;
                        }
                    });
                });
            if !open { self.janela_erro = None; }
        }

        // Success modal
        if let Some(msg) = self.janela_ok.clone() {
            let mut open = true;
            egui::Window::new("✅")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_green))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_green.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new("✅").size(40.0).color(self.tema.neon_green));
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new(&msg).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        if ui.add(
                            self.neon_button("OK", true, false)
                                .min_size(egui::vec2(120.0, 40.0))
                        ).clicked() {
                            self.janela_ok = None;
                        }
                    });
                });
            if !open { self.janela_ok = None; }
        }

        // Atualização
        if self.janela_update && self.update_disponivel.is_some() {
            let mut open = true;
            egui::Window::new("🔄  Atualização")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_cyan))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(24))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        self.ui_atualizacao(ui);
                        ui.add_space(10.0);
                        if ui.add(self.neon_button("Fechar", false, false)).clicked() {
                            self.janela_update = false;
                        }
                    });
                });
            if !open { self.janela_update = false; }
        }
        
        // Confirmation modal
        if let Some((texto, acao)) = self.janela_confirmar.take() {
            let mut open = true;
            let mut confirmado = false;
            let mut cancelado = false;
            egui::Window::new("Confirmar")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.5, self.tema.neon_amber))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_amber.gamma_multiply(0.2),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(&texto).size(14.0).color(self.tema.text_primary));
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(16.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(
                                    self.neon_button("Cancelar", false, false)
                                ).clicked() {
                                    cancelado = true;
                                }
                                ui.add_space(12.0);
                                if ui.add(
                                    self.neon_button("Confirmar", true, false)
                                ).clicked() {
                                    confirmado = true;
                                }
                            });
                        });
                    });
                });
            if confirmado {
                acao(self);
            } else if open && !cancelado {
                self.janela_confirmar = Some((texto, acao));
            }
        }
        
        // Kindle config
        if self.janela_kindle {
            let mut open = true;
            egui::Window::new("📧  Kindle")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.5)))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("ENVIAR PARA KINDLE").size(20.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(8.0);
                        ui.label(egui::RichText::new(
                            "1) Amazon > Conteúdo e dispositivos > Preferências > Documentos pessoais
                             Adicione seu e-mail @kindle.com e autorize seu e-mail de envio.
                             2) Use SENHA DE APP (não a senha normal).
                             3) USB: app copia direto se Kindle conectado."
                        ).size(12.0).color(self.tema.text_secondary));
                        ui.add_space(10.0);
                        match kindle::localizar_kindle_usb() {
                            Some(docs) => {
                                ui.label(
                                    egui::RichText::new(format!("✓ Kindle conectado por USB: {}", docs.display()))
                                        .size(12.0)
                                        .color(self.tema.neon_green),
                                );
                            }
                            None => {
                                ui.label(
                                    egui::RichText::new("Kindle USB não detectado — o envio será por e-mail.")
                                        .size(11.0)
                                        .color(self.tema.text_muted),
                                );
                            }
                        }
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        let campo = |ui: &mut egui::Ui, rotulo: &str, texto: &mut String, senha: bool| {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(rotulo).size(12.0).color(self.tema.text_secondary));
                                ui.add_space(8.0);
                                let fonte = egui::FontId::proportional(14.0);
                                if senha {
                                    ui.add(egui::TextEdit::singleline(texto).password(true).font(fonte).desired_width(f32::INFINITY)
                                        );
                                } else {
                                    ui.add(egui::TextEdit::singleline(texto).font(fonte).desired_width(f32::INFINITY)
                                        );
                                }
                            });
                        };
                        
                        campo(ui, "E-mail @kindle.com", &mut self.k_kindle_email, false);
                        ui.add_space(10.0);
                        campo(ui, "Seu e-mail", &mut self.k_smtp_email, false);
                        ui.add_space(10.0);
                        
                        ui.label(egui::RichText::new("Provedor").size(12.0).color(self.tema.text_secondary));
                        egui::ComboBox::from_id_salt("provedor")
                            .selected_text(&self.k_provedor)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for (nome, srv, porta) in kindle::presets() {
                                    if ui.selectable_label(self.k_provedor == nome, nome).clicked() {
                                        self.k_provedor = nome.to_string();
                                        self.k_servidor = srv.to_string();
                                        self.k_porta = porta;
                                    }
                                }
                            });
                        ui.add_space(10.0);
                        
                        if self.k_provedor == "Outro" {
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("SMTP").size(12.0).color(self.tema.text_secondary));
                                ui.add_space(8.0);
                                ui.add(egui::TextEdit::singleline(&mut self.k_servidor).font(egui::FontId::proportional(14.0)).desired_width(180.0));
                                ui.add_space(12.0);
                                ui.label(egui::RichText::new("Porta").size(12.0).color(self.tema.text_secondary));
                                ui.add_space(4.0);
                                ui.add(egui::DragValue::new(&mut self.k_porta).speed(1).range(1..=65535));
                            });
                            ui.add_space(10.0);
                        }
                        
                        campo(ui, "Senha de app", &mut self.k_smtp_senha, true);
                        ui.add_space(10.0);
                        
                        if !credentials::cofre_disponivel() {
                            ui.label(egui::RichText::new("⚠ Cofre indisponível - senha temporária").size(11.0).color(self.tema.warning));
                        }
                        ui.checkbox(&mut self.k_lembrar, "Lembrar senha (cofre do sistema)");
                        
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(self.neon_button("Cancelar", false, false)).clicked() {
                                    self.janela_kindle = false;
                                }
                                ui.add_space(12.0);
                                if ui.add(self.neon_button("Salvar", true, false)).clicked() {
                                    self.salvar_config_kindle();
                                    self.janela_kindle = false;
                                }
                            });
                        });
                    });
                });
            if !open { self.janela_kindle = false; }
        }
        
        // UI Config
        if self.janela_ui {
            let mut open = true;
            egui::Window::new("⚙️  Configurações")
                .open(&mut open)
                .resizable(false)
                .collapsible(false)
                .vscroll(true)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_elevated)
                    .corner_radius(egui::CornerRadius::same(16))
                    .stroke(egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.5)))
                    .shadow(egui::epaint::Shadow {
                        color: self.tema.neon_cyan.gamma_multiply(0.15),
                        offset: [0, 12],
                        blur: 40,
                        spread: 0,
                    })
                    .inner_margin(egui::Margin::same(28))
                )
                .show(ctx, |ui| {
                    ui.vertical(|ui| {
                        ui.label(egui::RichText::new("TEMA UJR").size(20.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(16.0);
                        
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_cyan);
                            ui.label(egui::RichText::new("Vermelho UJR (primário)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_magenta);
                            ui.label(egui::RichText::new("Dourado UJR (secundário)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_amber);
                            ui.label(egui::RichText::new("Âmbar (quente)").size(12.0).color(self.tema.text_secondary));
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.neon_green);
                            ui.label(egui::RichText::new("Creme (destaque)").size(12.0).color(self.tema.text_secondary));
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_deep);
                            ui.label("Fundo profundo");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_base);
                            ui.label("Base");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_elevated);
                            ui.label("Superfície elevada");
                        });
                        ui.horizontal(|ui| {
                            ui.color_edit_button_srgba(&mut self.tema.bg_glass);
                            ui.label("Vidro");
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        
                        ui.add(egui::Slider::new(&mut self.tema.neon_intensity, 0.0..=1.0).text("Intensidade Neon"));
                        ui.add_space(8.0);
                        ui.add(egui::Slider::new(&mut self.tema.opacity_bg, 0.0..=0.1).text("Opacidade BG Image"));
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.tema.animate_bg, "Animar fundo neon");
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.tema.show_recommendations, "Mostrar recomendações");
                        
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.label("Resolução capas:");
                            let rotulos = [
                                "1x — 471×660", "2x — 942×1320", "3x — 1080p ~1413×1980",
                                "4x — ~1884×2640", "5x — ~2355×3300", "6x — 4K ~2826×3960",
                            ];
                            egui::ComboBox::from_id_salt("capa_escala")
                                .selected_text(rotulos[(self.capa_escala.clamp(1, 6) - 1) as usize])
                                .show_ui(ui, |ui| {
                                    for e in 1..=6u32 {
                                        ui.selectable_value(&mut self.capa_escala, e, rotulos[(e - 1) as usize]);
                                    }
                                });
                        });
                        
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.tema.bg_image).hint_text("Caminho imagem de fundo (opcional)").desired_width(300.0).font(egui::FontId::proportional(14.0)));
                            if ui.button("📁").clicked() { }
                        });
                        
                        ui.add_space(16.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.label(egui::RichText::new("ATUALIZAÇÕES").size(12.0).strong().color(self.tema.neon_cyan));
                        ui.add_space(6.0);
                        self.ui_atualizacao(ui);
                        
                        ui.add_space(20.0);
                        ui.separator();
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(self.neon_button("Cancelar", false, false)).clicked() {
                                    self.janela_ui = false;
                                }
                                ui.add_space(12.0);
                                if ui.add(self.neon_button("Aplicar", true, false)).clicked() {
                                    self.tema.salvar();
                                    let mut cfg = carregar_ui_config();
                                    cfg.insert("capa_escala".into(), serde_json::json!(self.capa_escala));
                                    cfg.insert("github_repo".into(), serde_json::json!(self.repo_github.trim()));
                                    cfg.insert("update_auto".into(), serde_json::json!(self.update_auto));
                                    salvar_ui_config(&cfg);
                                    aplicar_visuals(ctx, &self.tema);
                                    self.janela_ui = false;
                                }
                            });
                        });
                    });
                });
            if !open { self.janela_ui = false; }
        }
    }
}

// ------------------------------------------------------------------ MAIN UI
impl eframe::App for MiaApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Animation time
        let dt = ctx.input(|i| i.stable_dt);
        self.draw_neon_background(&ctx, ctx.viewport_rect(), dt);
        
        // Drain messages
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Autores(a) => {
                    self.autores = a;
                    self.autores_carregando = false;
                    self.pedir_obras_catalogo();
                    self.iniciar_indice_auto();
                }
                Msg::Obras(o) => {
                    self.obras = o;
                    self.pagina = 0;
                    self.pedir_capas_pagina();
                }
                Msg::Anos(a) => {
                    self.anos_autor = a;
                    if !self.filtro_ano.is_empty() && self.filtro_ano != "Todos os Anos" && !self.anos_autor.contains(&self.filtro_ano) {
                        self.filtro_ano.clear();
                        self.pedir_obras_catalogo();
                    }
                }
                Msg::DownloadOk { fmt } => {
                    self.atividade = None;
                    self.subtitulo = format!("Download concluído em {fmt}");
                    som::tocar_fim();
                    self.atualizar_view();
                }
                Msg::DownloadFalha(e) => {
                    self.atividade = None;
                    self.janela_erro = Some(e);
                }
                Msg::CapaPronta { chave, img } => {
                    let tex = ctx.load_texture(&chave, img, egui::TextureOptions::LINEAR);
                    self.capas.insert(chave, tex);
                }
                Msg::SyncProgresso(s) => { self.subtitulo = s; }
                Msg::SyncFim(n, t, falhas) => {
                    self.sync_pendente = None;
                    self.sync_fim_pendente = true;
                    self.stats = (n as i64, t as i64);
                    self.subtitulo = format!("Sincronização: {n}/{t} autores");
                    self.titulos_cache = None;
                    self.atualizar_view();
                    if !falhas.is_empty() {
                        self.janela_erro = Some(format!(
                            "Sincronização concluída, mas {} autor(es) falharam:\n{}",
                            falhas.len(),
                            falhas.join(", ")
                        ));
                    } else {
                        som::tocar_fim();
                    }
                }
                Msg::IndiceProgresso(s) => { self.subtitulo = s; }
                Msg::IndiceFim { obras, feitos, total, falhas, completo } => {
                    self.indice_pendente = None;
                    self.titulos_cache = None;
                    self.subtitulo = format!("Índice rápido: {obras} obra(s) nova(s) · {feitos}/{total} fontes");
                    if completo {
                        let mut cfg = carregar_config();
                        cfg.insert(
                            "indice_rapido_versao".into(),
                            serde_json::json!(env!("CARGO_PKG_VERSION")),
                        );
                        salvar_config(&cfg);
                    }
                    self.atualizar_view();
                    if !falhas.is_empty() {
                        self.janela_erro = Some(format!(
                            "Indexação concluída, mas {} fonte(s) falharam (a sincronização completa ainda pode encontrá-las):\n{}",
                            falhas.len(),
                            falhas.join("\n")
                        ));
                    } else if completo {
                        som::tocar_fim();
                    }
                }
                Msg::Ok(s) => { self.atividade = None; self.janela_ok = Some(s); }
                Msg::Falha(e) => { self.janela_erro = Some(e); }
                Msg::UpdateResultado(r) => {
                    self.verificando_update = false;
                    // Se esta tag já foi aplicada (mesmo que a versão compilada
                    // ainda seja a antiga, como no repositório de testes v9.9.9),
                    // não anuncia de novo a mesma atualização.
                    let cfg = carregar_ui_config();
                    let aplicado = get_bool(&cfg, "update_aplicado", false);
                    let aplicado_tag = get_str(&cfg, "update_aplicado_tag");
                    let ja_aplicada = aplicado
                        && !aplicado_tag.is_empty()
                        && r.tag.eq_ignore_ascii_case(&aplicado_tag);
                    if updater::mais_nova(&r.tag, updater::versao_atual()) && !ja_aplicada {
                        self.subtitulo = format!("Atualização disponível: {}", r.tag);
                        self.update_progresso = None;
                        self.update_baixado = false;
                        self.update_disponivel = Some(r);
                        self.janela_update = true;
                    } else {
                        self.subtitulo = format!("Versão {} (mais recente)", updater::versao_atual());
                        if self.update_check_manual {
                            self.janela_ok = Some(if ja_aplicada {
                                format!("A atualização {} já foi aplicada neste computador.", r.tag)
                            } else {
                                format!(
                                    "Você já está na versão mais recente ({}).",
                                    updater::versao_atual()
                                )
                            });
                        }
                    }
                }
                Msg::UpdateProgresso { lido, total } => {
                    self.update_progresso = Some((lido, total));
                }
                Msg::UpdateBaixado => {
                    self.update_progresso = None;
                    self.update_baixado = true;
                    // Registra a tag baixada; main.rs a converte em
                    // "update_aplicado_tag" depois de trocar o executável.
                    if let Some(rel) = &self.update_disponivel {
                        let mut cfg = carregar_ui_config();
                        cfg.insert("update_pendente".into(), serde_json::json!(rel.tag));
                        salvar_ui_config(&cfg);
                    }
                    som::tocar_fim();
                }
                Msg::UpdateErro(e) => {
                    self.verificando_update = false;
                    self.update_progresso = None;
                    self.janela_erro = Some(e);
                }
            }
        }

        // Verificação automática de atualizações ao abrir o app (silenciosa)
        if self.update_auto && !self.update_auto_feito {
            self.update_auto_feito = true;
            self.buscar_atualizacoes(false);
        }
        
        // (O fundo profundo é desenhado em `draw_neon_background`; pintar por
        // cima aqui esconderia as texturas e a luz.)
        
        // ===== TOP BAR =====
        let topo = egui::Panel::top("top_bar")
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base.gamma_multiply(0.94))
                .inner_margin(egui::Margin::symmetric(26, 12))
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    // Marca em bloco vermelho (cartaz)
                    pintar_marca(ui, &self.tema, 62.0, 30.0);
                    ui.add_space(12.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("ARQUIVO REVOLUCIONÁRIO")
                                .size(9.5)
                                .strong()
                                .color(self.tema.text_secondary)
                                .family(egui::FontFamily::Monospace),
                        );
                        ui.label(
                            egui::RichText::new(format!("Biblioteca digital · v{}", env!("CARGO_PKG_VERSION")))
                                .size(9.5)
                                .color(self.tema.text_dim),
                        );
                    });
                    
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        // Pulso vermelho (sinal de vida)
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        let pulso = (self.bg_time as f32 * 1.6).sin() * 0.5 + 0.5;
                        ui.painter().circle_filled(dot.center(), 2.5, self.tema.neon_cyan);
                        ui.painter().circle_stroke(
                            dot.center(),
                            3.0 + 4.0 * pulso,
                            egui::Stroke::new(1.0, self.tema.neon_cyan.gamma_multiply(0.35 * (1.0 - pulso))),
                        );
                        ui.add_space(10.0);
                        // Stats
                        if self.stats.1 > 0 {
                            ui.label(egui::RichText::new(format!("{} / {} autores", self.stats.0, self.stats.1)).size(11.0).color(self.tema.text_dim));
                            ui.add_space(16.0);
                        }
                        
                        // Activity bar
                        if let Some((texto, frac)) = self.atividade.clone() {
                            ui.add_space(16.0);
                            let w = 280.0;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new(&texto).size(11.0).color(self.tema.text_secondary));
                                if frac < 0.0 {
                                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 6.0), egui::Sense::hover());
                                    let p = ui.painter();
                                    let t = (ctx.input(|i| i.time) * 2.5).sin() * 0.5 + 0.5;
                                    let seg = (w * 0.35).clamp(50.0, 140.0);
                                    let x0 = rect.left() + t as f32 * (w - seg);
                                    // Neon progress bar
                                    p.rect_filled(
                                        egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x0 + seg, rect.bottom())),
                                        3.0,
                                        self.tema.neon_cyan,
                                    );
                                    p.rect_filled(
                                        egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2(x0 + seg, rect.bottom())),
                                        3.0,
                                        self.tema.neon_cyan.gamma_multiply(0.3),
                                    );
                                } else {
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(w)
                                            .desired_height(6.0)
                                            .text(format!("{:.0}%", frac * 100.0))
                                            .fill(self.tema.neon_cyan)
                                            ,
                                    );
                                }
                            });
                        }
                    });
                });
            });

        // Fio de impressão na base do cabeçalho + marca vermelha.
        {
            let r = topo.response.rect;
            let p = ui.painter();
            p.hline(
                r.left()..=r.right(),
                r.bottom(),
                egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.07)),
            );
            p.hline(
                r.left()..=r.left() + 96.0,
                r.bottom(),
                egui::Stroke::new(2.0, self.tema.neon_cyan.gamma_multiply(0.9)),
            );
        }
        
        // ===== SEARCH BAR (Catalog only) =====
        if matches!(self.aba, Aba::Catalogo) {
            egui::Panel::top("search_bar")
                .frame(egui::Frame::NONE
                    .fill(self.tema.bg_deep.gamma_multiply(0.78))
                    .inner_margin(egui::Margin::symmetric(24, 10))
                )
                .show(ui, |ui| {
                    let barra = egui::Frame::NONE
                        .fill(self.tema.bg_elevated.gamma_multiply(0.96))
                        .corner_radius(egui::CornerRadius::same(14))
                        .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.08)))
                        .inner_margin(egui::Margin::symmetric(18, 14))
                        .shadow(egui::epaint::Shadow {
                            color: egui::Color32::from_black_alpha(90),
                            offset: [0, 6],
                            blur: 26,
                            spread: 0,
                        })
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (lupa, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
                                let c = lupa.center() - egui::vec2(1.0, 1.0);
                                ui.painter().circle_stroke(
                                    c,
                                    5.5,
                                    egui::Stroke::new(1.5, self.tema.text_muted),
                                );
                                ui.painter().line_segment(
                                    [
                                        egui::pos2(c.x + 4.0, c.y + 4.0),
                                        egui::pos2(c.x + 8.5, c.y + 8.5),
                                    ],
                                    egui::Stroke::new(1.5, self.tema.text_muted),
                                );
                                
                                let resp_busca = ui.add(
                                    egui::TextEdit::singleline(&mut self.busca_global)
                                        .hint_text("Buscar autor, título, ano…")
                                        .font(egui::FontId::proportional(15.0))
                                        .desired_width(f32::INFINITY)
                                        .background_color(self.tema.bg_deep.gamma_multiply(0.75))
                                        .margin(egui::Margin::symmetric(10, 6))
                                );
                                self.selecionar_tudo_com_ctrl_a(ui, &resp_busca, &self.busca_global);
                                
                                if !self.busca_global.is_empty() {
                                    if ui.add(
                                        egui::Button::new("✕")
                                            .fill(egui::Color32::TRANSPARENT)
                                            .corner_radius(egui::CornerRadius::same(6))
                                            .min_size(egui::vec2(32.0, 32.0))
                                    ).clicked() {
                                        self.busca_global.clear();
                                        self.atualizar_view();
                                    }
                                }
                                
                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(12.0);
                                
                                if !self.filtro_autor.is_empty() || !self.filtro_ano.is_empty() || !self.filtro_titulo.is_empty() || self.autor_selecionado.is_some() {
                                    if ui.add(
                                        egui::Button::new(egui::RichText::new("Limpar").size(12.0).color(self.tema.text_secondary))
                                            .fill(egui::Color32::TRANSPARENT)
                                            .corner_radius(egui::CornerRadius::same(8))
                                    ).clicked() {
                                        self.filtro_autor.clear();
                                        self.filtro_ano.clear();
                                        self.filtro_titulo.clear();
                                        self.busca_global.clear();
                                        self.anos_autor.clear();
                                        self.autor_selecionado = None;
                                        self.atualizar_view();
                                    }
                                }
                            });
                        });

                    // Fio vermelho e luz de varredura na base da busca.
                    let br = barra.response.rect;
                    let p = ui.painter();
                    p.rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(br.left() + 1.0, br.top() + 11.0),
                            egui::vec2(3.0, br.height() - 22.0),
                        ),
                        2.0,
                        self.tema.neon_cyan,
                    );
                    let pulso = (self.bg_time as f32 * 1.1).sin() * 0.5 + 0.5;
                    let centro = br.left() + br.width() * (0.2 + 0.6 * pulso);
                    p.rect_filled(
                        egui::Rect::from_center_size(
                            egui::pos2(centro, br.bottom()),
                            egui::vec2(br.width() * 0.34, 2.0),
                        ),
                        1.0,
                        self.tema.neon_cyan.gamma_multiply(0.05 + 0.12 * pulso),
                    );
                });
        }
        
        // ===== SIDEBAR =====
        egui::Panel::left("sidebar")
            .exact_size(240.0)
            .frame(egui::Frame::NONE
                .fill(self.tema.bg_base.gamma_multiply(0.92))
                .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.06)))
                .inner_margin(egui::Margin::symmetric(16, 20))
            )
            .show(ui, |ui| {
                // Espaçamento mais apertado: no tamanho padrão da janela
                // (1240×780) todas as ações da barra lateral precisam caber.
                ui.spacing_mut().item_spacing.y = 4.0;

                // Marca
                ui.vertical_centered(|ui| {
                    ui.add_space(10.0);
                    pintar_marca(ui, &self.tema, 94.0, 40.0);
                    ui.add_space(9.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("★").size(9.0).color(self.tema.neon_magenta));
                        ui.label(
                            egui::RichText::new("BIBLIOTECA")
                                .size(9.0)
                                .strong()
                                .color(self.tema.text_muted)
                                .family(egui::FontFamily::Monospace),
                        );
                        ui.label(egui::RichText::new("★").size(9.0).color(self.tema.neon_magenta));
                    });
                    ui.add_space(18.0);
                    
                    // Fio de impressão com marca vermelha central
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
                    let p = ui.painter();
                    p.hline(
                        rect.left() + 18.0..=rect.right() - 18.0,
                        rect.center().y,
                        egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.11)),
                    );
                    let meio = rect.center().x;
                    p.hline(
                        meio - 26.0..=meio + 26.0,
                        rect.center().y,
                        egui::Stroke::new(2.0, self.tema.neon_cyan),
                    );
                    ui.add_space(20.0);
                });
                
                // Nav
                let nav_items = [
                    (Aba::Catalogo, Icone::Catalogo, "Catálogo", "Buscar e baixar obras"),
                    (Aba::Downloads, Icone::Downloads, "Downloads", "Arquivos locais"),
                ];
                
                for (aba, icone, titulo, desc) in nav_items {
                    let ativo = self.aba == aba;
                    let resp = linha_nav(ui, icone, titulo, ativo, &self.tema);
                    if resp.clicked() {
                        self.aba = aba;
                        self.atualizar_view();
                    }
                    if resp.hovered() {
                        resp.on_hover_text(desc);
                    }
                    ui.add_space(6.0);
                }
                
                ui.add_space(18.0);

                // Formato global de download
                ui.horizontal(|ui| {
                    let (marca, _) = ui.allocate_exact_size(egui::vec2(9.0, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(marca, 0.0, self.tema.neon_cyan);
                    ui.label(
                        egui::RichText::new("FORMATO DE DOWNLOAD")
                            .size(9.0)
                            .strong()
                            .color(self.tema.text_dim)
                            .family(egui::FontFamily::Monospace),
                    );
                });
                ui.add_space(8.0);
                let mut sel = self.formato.clone();
                egui::ComboBox::from_id_salt("fmt_sidebar")
                    .selected_text(egui::RichText::new(&sel).size(13.0).strong().color(self.tema.neon_cyan))
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for f in crate::converter::FORMATOS {
                            ui.selectable_value(&mut sel, f.to_string(), f);
                        }
                    });
                if sel != self.formato {
                    self.mudar_formato(&sel);
                }
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Os próximos downloads usarão este formato.")
                        .size(9.5)
                        .color(self.tema.text_dim),
                );

                ui.add_space(24.0);
                
                // Divider
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 2.0), egui::Sense::hover());
                let p = ui.painter();
                p.hline(
                    rect.left()..=rect.right(),
                    rect.center().y,
                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.09)),
                );
                p.hline(
                    rect.left()..=rect.left() + 22.0,
                    rect.center().y,
                    egui::Stroke::new(2.0, self.tema.neon_cyan.gamma_multiply(0.85)),
                );
                ui.add_space(16.0);
                
                // Actions
                ui.horizontal(|ui| {
                    let (marca, _) = ui.allocate_exact_size(egui::vec2(9.0, 1.0), egui::Sense::hover());
                    ui.painter().rect_filled(marca, 0.0, self.tema.neon_cyan);
                    ui.label(
                        egui::RichText::new("AÇÕES")
                            .size(9.0)
                            .strong()
                            .color(self.tema.text_dim)
                            .family(egui::FontFamily::Monospace),
                    );
                });
                ui.add_space(10.0);
                
                let actions = [
                    (Icone::Sincronizar, "Sincronizar"),
                    (Icone::Indexar, "Indexar acervo"),
                    (Icone::Kindle, "Kindle"),
                    (Icone::Config, "Configurações"),
                ];
                
                for (icone, label) in actions {
                    let resp = linha_acao(ui, icone, label, &self.tema);
                    if resp.clicked() {
                        match label {
                            "Sincronizar" => self.alternar_sync(),
                            "Indexar acervo" => self.alternar_indice(),
                            "Kindle" => self.abrir_config_kindle(),
                            "Configurações" => self.janela_ui = true,
                            _ => {}
                        }
                    }
                    ui.add_space(4.0);
                }
                
                if let Some(_) = &self.sync_pendente {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new("Sincronizando...").size(11.0).color(self.tema.neon_cyan));
                    });
                }
                if let Some(_) = &self.indice_pendente {
                    ui.add_space(16.0);
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(egui::RichText::new("Indexando títulos...").size(11.0).color(self.tema.neon_cyan));
                    });
                }

                // Composição construtivista no rodapé + versão.
                let restante = ui.available_rect_before_wrap();
                if restante.height() > 150.0 {
                    let p = ui.painter();
                    let base = egui::Rect::from_min_size(
                        egui::pos2(restante.left() + 4.0, restante.bottom() - 92.0),
                        egui::vec2(restante.width() - 8.0, 56.0),
                    );
                    p.rect_filled(
                        egui::Rect::from_min_size(base.left_top(), egui::vec2(base.width() * 0.5, 1.5)),
                        0.0,
                        self.tema.text_primary.gamma_multiply(0.10),
                    );
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            base.left_bottom(),
                            egui::pos2(base.left() + base.width() * 0.42, base.top()),
                            egui::pos2(base.left() + base.width() * 0.84, base.bottom()),
                        ],
                        self.tema.neon_cyan.gamma_multiply(0.16),
                        egui::Stroke::NONE,
                    ));
                    p.circle_stroke(
                        egui::pos2(base.right() - 18.0, base.top() + 16.0),
                        15.0,
                        egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.20)),
                    );
                    p.circle_filled(
                        egui::pos2(base.right() - 18.0, base.top() + 16.0),
                        3.0,
                        self.tema.neon_magenta.gamma_multiply(0.8),
                    );
                    p.text(
                        egui::pos2(restante.left() + 2.0, restante.bottom() - 8.0),
                        egui::Align2::LEFT_BOTTOM,
                        concat!("v", env!("CARGO_PKG_VERSION")),
                        egui::FontId::monospace(9.0),
                        self.tema.text_dim,
                    );
                }
            });
        
        // ===== CENTRAL PANEL =====
        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    // Sem preenchimento: o fundo (gradiente, geometria e luz)
                    // aparece atrás da grade, dando profundidade.
                    .inner_margin(egui::Margin::symmetric(40, 0)),
            )
            .show(ui, |ui| {
                // Controls panel (Catalog only)
                if matches!(self.aba, Aba::Catalogo) {
                    let filtros = egui::Frame::NONE
                        .fill(self.tema.bg_elevated.gamma_multiply(0.76))
                        .corner_radius(egui::CornerRadius::same(12))
                        .stroke(egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.07)))
                        .inner_margin(egui::Margin::symmetric(20, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                // Autor filter
                                let resp_autor = ui.add(
                                    egui::TextEdit::singleline(&mut self.filtro_autor)
                                        .hint_text("Filtrar autor…")
                                        .desired_width(180.0)
                                        .font(egui::FontId::proportional(14.0))
                                        
                                );
                                self.selecionar_tudo_com_ctrl_a(ui, &resp_autor, &self.filtro_autor);
                                if ui.add(self.neon_button("Filtrar", false, true)).clicked() {
                                    self.filtrar_autor();
                                }
                                self.autocomplete(ui, &resp_autor, Sugestao::Autor);
                                
                                ui.add_space(16.0);
                                ui.separator();
                                ui.add_space(16.0);
                                
                                // Year dropdown
                                let rotulo_ano = if self.filtro_ano.is_empty() { "Todos os Anos".to_string() } else { self.filtro_ano.clone() };
                                egui::ComboBox::from_id_salt("filtro_ano")
                                    .selected_text(&rotulo_ano)
                                    .width(130.0)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(self.filtro_ano.is_empty(), "Todos os Anos").clicked() {
                                            self.filtro_ano.clear();
                                            self.pedir_obras_catalogo();
                                        }
                                        for ano in self.anos_autor.clone() {
                                            if ui.selectable_label(self.filtro_ano == ano, &ano).clicked() {
                                                self.filtro_ano = ano;
                                                self.pedir_obras_catalogo();
                                            }
                                        }
                                    });
                                
                                ui.add_space(16.0);
                                ui.separator();
                                ui.add_space(16.0);
                                
                                // Title filter
                                let resp_titulo = ui.add(
                                    egui::TextEdit::singleline(&mut self.filtro_titulo)
                                        .hint_text("Filtrar título…")
                                        .desired_width(220.0)
                                        .font(egui::FontId::proportional(14.0))
                                        
                                );
                                self.selecionar_tudo_com_ctrl_a(ui, &resp_titulo, &self.filtro_titulo);
                                if ui.add(self.neon_button("Buscar", true, true)).clicked() {
                                    self.pedir_obras_catalogo();
                                }
                                self.autocomplete(ui, &resp_titulo, Sugestao::Titulo);
                            });
                        });

                    // Marca vermelha no painel de filtros.
                    {
                        let r = filtros.response.rect;
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(
                                egui::pos2(r.left() + 1.0, r.top() + 10.0),
                                egui::vec2(3.0, r.height() - 20.0),
                            ),
                            2.0,
                            self.tema.neon_cyan.gamma_multiply(0.9),
                        );
                    }
                    ui.add_space(16.0);
                } else {
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new(format!("Arquivos em {}", paths::pasta_docs().display())).size(12.0).color(self.tema.text_muted));
                    ui.add_space(16.0);
                }
                
                // Pagination
                if !self.obras.is_empty() {
                    let total_paginas = self.obras.len().div_ceil(POR_PAGINA).max(1);
                    self.pagina = self.pagina.min(total_paginas - 1);
                    ui.horizontal(|ui| {
                        // Contador em estilo técnico.
                        let (ponto, _) = ui.allocate_exact_size(egui::vec2(5.0, 5.0), egui::Sense::hover());
                        ui.painter().circle_filled(ponto.center(), 2.0, self.tema.neon_cyan);
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("{:02}", self.obras.len()))
                                .size(12.0)
                                .strong()
                                .color(self.tema.text_primary)
                                .family(egui::FontFamily::Monospace),
                        );
                        ui.label(
                            egui::RichText::new("OBRAS")
                                .size(9.0)
                                .color(self.tema.text_dim)
                                .family(egui::FontFamily::Monospace),
                        );
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new(format!("PÁGINA {:02}/{:02}", self.pagina + 1, total_paginas))
                                .size(9.0)
                                .color(self.tema.text_dim)
                                .family(egui::FontFamily::Monospace),
                        );
                        ui.add_space(14.0);
                        let (risco, _) = ui.allocate_exact_size(egui::vec2(1.0, 14.0), egui::Sense::hover());
                        ui.painter().rect_filled(risco, 0.0, self.tema.text_primary.gamma_multiply(0.12));
                        ui.add_space(14.0);

                        let window = 3;
                        let start = self.pagina.saturating_sub(window);
                        let end = (self.pagina + window + 1).min(total_paginas);
                        let mut pages: Vec<usize> = (start..end).collect();
                        if start > 0 { pages.insert(0, 0); pages.insert(1, usize::MAX); }
                        if end < total_paginas { pages.push(usize::MAX); pages.push(total_paginas - 1); }
                        for p in pages {
                            if p == usize::MAX {
                                ui.label(egui::RichText::new("…").color(self.tema.text_dim));
                            } else {
                                let active = p == self.pagina;
                                let label = (p + 1).to_string();
                                let btn = if active {
                                    self.neon_button(&label, true, true)
                                } else {
                                    self.neon_button(&label, false, true)
                                };
                                let resp = ui.add(btn.min_size(egui::vec2(30.0, 30.0)));
                                if active {
                                    let pulso = (self.bg_time as f32 * 1.3).sin() * 0.5 + 0.5;
                                    ui.painter().rect_stroke(
                                        resp.rect.expand(1.5),
                                        egui::CornerRadius::same(9),
                                        egui::Stroke::new(
                                            1.0,
                                            self.tema.neon_cyan.gamma_multiply(0.15 + 0.20 * pulso),
                                        ),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                if resp.clicked() && !active {
                                    self.pagina = p;
                                    self.pedir_capas_pagina();
                                }
                            }
                        }
                    });
                    ui.add_space(14.0);
                }
                
                // Grid
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .show(ui, |ui| {
                        let gap = 16.0;
                        // "Preencher linha": usa toda a largura disponível e
                        // adiciona colunas conforme o espaço horizontal cresce,
                        // respeitando uma largura mínima confortável por card.
                        // A margem lateral já vem do CentralPanel (simétrica),
                        // então os cards ficam equidistantes das duas bordas.
                        let avail = ui.available_width().max(1.0);
                        let min_card = 140.0;
                        let cols = (((avail + gap) / (min_card + gap)).floor() as usize).max(1);
                        let card_w =
                            (avail - cols.saturating_sub(1) as f32 * gap) / cols as f32;
                        
                        let start = self.pagina * POR_PAGINA;
                        let end = (start + POR_PAGINA).min(self.obras.len());
                        let mut first_row = true;
                        let mut idx = start;
                        
                        while idx < end {
                            if !first_row {
                                // Prateleira: fio de impressão + marca vermelha.
                                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 8.0), egui::Sense::hover());
                                let p = ui.painter();
                                let y = rect.center().y;
                                p.hline(
                                    rect.left()..=rect.right(),
                                    y,
                                    egui::Stroke::new(1.0, self.tema.text_primary.gamma_multiply(0.05)),
                                );
                                p.hline(
                                    rect.left()..=rect.left() + 26.0,
                                    y,
                                    egui::Stroke::new(2.0, self.tema.neon_cyan.gamma_multiply(0.8)),
                                );
                                p.circle_filled(
                                    egui::pos2(rect.right() - 4.0, y),
                                    1.5,
                                    self.tema.neon_magenta.gamma_multiply(0.6),
                                );
                                ui.add_space(8.0);
                            }
                            first_row = false;
                            
                            let cols_this = (end - idx).min(cols);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for _ in 0..cols_this {
                                    if idx >= end { break; }
                                    self.card_ui(ui, idx, card_w);
                                    idx += 1;
                                }
                            });
                            ui.add_space(12.0);
                        }
                        
                        if self.obras.is_empty() {
                            ui.add_space(90.0);
                            ui.centered_and_justified(|ui| {
                                ui.vertical_centered(|ui| {
                                    let (emblema, _) = ui.allocate_exact_size(
                                        egui::vec2(190.0, 130.0),
                                        egui::Sense::hover(),
                                    );
                                    pintar_emblema(ui.painter(), emblema, &self.tema);
                                    ui.add_space(16.0);
                                    ui.label(egui::RichText::new("Nenhuma obra encontrada").size(18.0).color(self.tema.text_secondary));
                                    ui.add_space(6.0);
                                    ui.label(egui::RichText::new("Ajuste os filtros ou sincronize o acervo").size(12.0).color(self.tema.text_dim));
                                });
                            });
                        }
                    });
            });
        
        // Modals
        self.janelas(&ctx);

        // Textura e vinheta por cima de tudo (dão matéria à interface).
        self.overlay_atmosfera(&ctx);
    }
}








