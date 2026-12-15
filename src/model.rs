//! Estruturas de dados compartilhadas entre a interface e as tarefas de fundo.
use crate::paths;
use crate::text::Obra;
use eframe::egui;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) struct CardObra {
    pub(crate) autor: String,
    pub(crate) titulo: String,
    pub(crate) ano: String,
    pub(crate) url: String,
    pub(crate) capa_url: String,
    pub(crate) fmt: Option<String>,
    pub(crate) caminho_local: Option<PathBuf>,
}

impl CardObra {
    pub(crate) fn de_obra(o: &Obra) -> Self {
        let mut caminho = None;
        for fmt in paths::FORMATOS {
            let p = paths::pasta_formato(fmt).join(format!(
                "{} - {} - {}.{}",
                o.autor,
                o.ano,
                o.titulo,
                fmt.to_lowercase()
            ));
            if p.exists() {
                caminho = Some(p);
                break;
            }
        }
        Self {
            autor: o.autor.clone(),
            titulo: o.titulo.clone(),
            ano: o.ano.clone(),
            url: o.url.clone(),
            capa_url: o.capa_url.clone(),
            fmt: None,
            caminho_local: caminho,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Aba {
    Catalogo,
    Downloads,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Sugestao {
    Autor,
    Titulo,
}

#[derive(Clone, Debug)]
pub(crate) enum Msg {
    Ok(String),
    Falha(String),
    Autores(HashMap<String, String>),
    Obras(Vec<CardObra>),
    Anos(Vec<String>),
    DownloadOk { fmt: String },
    DownloadFalha(String),
    CapaPronta { chave: String, img: egui::ColorImage },
    CapasArteAtualizada(Vec<String>),
    SyncProgresso(String),
    SyncFim(usize, usize, Vec<String>),
    IndiceProgresso(String),
    IndiceFim {
        obras: usize,
        feitos: usize,
        total: usize,
        falhas: Vec<String>,
        completo: bool,
    },
    UpdateResultado(crate::updater::Release),
    UpdateProgresso { lido: u64, total: u64 },
    UpdateBaixado,
    UpdateErro(String),
}
