//! Banco SQLite — mesmo schema do app Python (mia_dados.db), para reaproveitar os dados.
use crate::paths;
use crate::text::{base_dir_de, norm, Obra};
use rusqlite::{params, Connection};

pub const DB_VERSAO: i64 = 4;

pub const OBRAS_INICIAIS: [(&str, &str, &str, &str, &str); 5] = [
    ("Karl Marx / Friedrich Engels", "Manifesto do Partido Comunista", "1848",
     "https://www.marxists.org/portugues/marx/1848/ManifestoDoPartidoComunista/manifesto.pdf", ""),
    ("Vladimir Lenin", "Que Fazer?", "1902",
     "https://www.marxists.org/portugues/lenin/1902/quefazer/fazer.pdf", ""),
    ("Vladimir Lenin", "O Estado e a Revolução", "1917",
     "https://www.marxists.org/portugues/lenin/1917/08/estado-e-a-revolucao.pdf", ""),
    ("Vladimir Lenin", "O Imperialismo, Fase Superior do Capitalismo", "1916",
     "https://www.marxists.org/portugues/lenin/1916/imperialismo/imperialismo.pdf", ""),
    ("Vladimir Lenin", "Esquerdismo, Doença Infantil do Comunismo", "1920",
     "https://www.marxists.org/portugues/lenin/1920/05/esquerdismo-doenca-infantil.pdf", ""),
];

pub fn urls_iniciais() -> std::collections::HashSet<String> {
    OBRAS_INICIAIS.iter().map(|o| o.3.to_string()).collect()
}

fn conectar() -> rusqlite::Result<Connection> {
    let conn = Connection::open(paths::db_path())?;
    // Indexação rápida e sincronização completa podem gravar ao mesmo tempo.
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    Ok(conn)
}

pub fn inicializar_banco() -> anyhow::Result<()> {
    let base = paths::pasta_base();
    std::fs::create_dir_all(&base)?;
    std::fs::create_dir_all(paths::pasta_capas())?;
    for f in paths::FORMATOS {
        std::fs::create_dir_all(paths::pasta_formato(f))?;
    }
    let conn = conectar()?;
    let versao: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if versao < DB_VERSAO {
        // v4: a tabela é recriada porque a mesma URL agora pode ter várias obras
        conn.execute("DROP TABLE IF EXISTS obras", [])?;
    }
    conn.execute(
        "CREATE TABLE IF NOT EXISTS obras (
            id INTEGER PRIMARY KEY AUTOINCREMENT, autor TEXT, titulo TEXT, ano TEXT,
            url TEXT, capa_url TEXT, UNIQUE(autor, titulo, url))",
        [],
    )?;
    conn.execute("CREATE TABLE IF NOT EXISTS autores_cache (nome TEXT PRIMARY KEY, url TEXT)", [])?;
    conn.execute("CREATE TABLE IF NOT EXISTS autores_sincronizados (autor TEXT PRIMARY KEY, url TEXT)", [])?;
    // Marca o que já foi visitado pela indexação rápida (índices de autor,
    // dicionário, seções temáticas, eBooks) — não confundir com sincronização completa.
    conn.execute(
        "CREATE TABLE IF NOT EXISTS indices_rapidos (chave TEXT PRIMARY KEY, em TEXT)",
        [],
    )?;

    if versao < DB_VERSAO {
        conn.execute("DELETE FROM autores_cache", [])?;
        conn.execute("DELETE FROM autores_sincronizados", [])?;
        conn.pragma_update(None, "user_version", DB_VERSAO)?;
        // volta a oferecer a sincronização completa (equivale ao sync_perguntado do Python)
        let mut cfg = crate::config::carregar_config();
        cfg.remove("sync_perguntado");
        crate::config::salvar_config(&cfg);
    }

    let mut stmt = conn.prepare(
        "INSERT OR IGNORE INTO obras (autor, titulo, ano, url, capa_url) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (autor, titulo, ano, url, capa) in OBRAS_INICIAIS {
        stmt.execute(params![autor, titulo, ano, url, capa])?;
    }
    Ok(())
}

fn row_para_obra(row: &rusqlite::Row) -> rusqlite::Result<Obra> {
    Ok(Obra {
        autor: row.get(1)?,
        titulo: row.get(2)?,
        ano: row.get(3)?,
        url: row.get(4)?,
        capa_url: row.get(5)?,
    })
}

const ORDEM_SQL: &str = "ORDER BY CASE WHEN ano GLOB '[0-9]*' THEN 0 ELSE 1 END, ano DESC, titulo";

pub fn consultar(sql: &str, params_: &[&dyn rusqlite::ToSql]) -> rusqlite::Result<Vec<Obra>> {
    let conn = conectar()?;
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map(params_, row_para_obra)?;
    rows.collect()
}

/// Obras do autor: por nome OU pela pasta dele no site (Engels enxerga a pasta 'marx').
/// Se `titulo_filtro` for Some, aplica busca fuzzy (casa_busca) no título.
pub fn obras_do_autor(
    autor: &str,
    autores_dict: &std::collections::HashMap<String, String>,
    ano: Option<&str>,
    titulo_filtro: Option<&str>,
) -> Vec<Obra> {
    let base = autores_dict.get(autor).map(|u| base_dir_de(u)).unwrap_or_default();
    let (cond, mut params): (&str, Vec<String>) = if !base.is_empty() {
        ("(autor = ?1 OR url LIKE ?2)", vec![autor.to_string(), format!("{}%", base)])
    } else {
        ("autor = ?1", vec![autor.to_string()])
    };
    let mut sql = format!("SELECT id, autor, titulo, ano, url, capa_url FROM obras WHERE {}", cond);
    if let Some(a) = ano {
        sql.push_str(" AND ano = ?3");
        params.push(a.to_string());
    }
    // Não filtramos por título no SQL (precisa de fuzzy match), fazemos em Rust depois
    sql.push_str(&format!(" {}", ORDEM_SQL));
    let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    let mut rows = consultar(&sql, &refs).unwrap_or_default();

    // Aplica filtro fuzzy no título se fornecido. Primeiro exige todas as
    // palavras relevantes; se nada casar, aceita qualquer uma (busca parcial).
    if let Some(termo) = titulo_filtro {
        let termo = termo.trim();
        if !termo.is_empty() {
            let estrito: Vec<Obra> = rows
                .iter()
                .filter(|o| crate::text::casa_busca(termo, &o.titulo))
                .cloned()
                .collect();
            if !estrito.is_empty() {
                rows = estrito;
            } else {
                let palavras = crate::text::tokens_relevantes(termo);
                rows.retain(|o| {
                    let alvo = crate::text::tokens_busca(&o.titulo).join(" ");
                    palavras.iter().any(|p| alvo.contains(p.as_str()))
                });
            }
        }
    }

    crate::text::deduplicar_obras(std::mem::take(&mut rows), Some(autor))
}

/// Anos distintos das obras do autor (mesmo critério de obras_do_autor), ordem decrescente.
pub fn anos_do_autor(autor: &str, autores_dict: &std::collections::HashMap<String, String>) -> Vec<String> {
    let base = autores_dict.get(autor).map(|u| base_dir_de(u)).unwrap_or_default();
    let (cond, params): (&str, Vec<String>) = if !base.is_empty() {
        ("(autor = ?1 OR url LIKE ?2)", vec![autor.to_string(), format!("{}%", base)])
    } else {
        ("autor = ?1", vec![autor.to_string()])
    };
    let sql = format!(
        "SELECT DISTINCT ano FROM obras WHERE {} AND ano != '' ORDER BY ano DESC",
        cond
    );
    let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|s| s as &dyn rusqlite::ToSql).collect();
    // query direta para anos (consultar espera as 6 colunas de Obra)
    conectar()
        .and_then(|c| {
            let mut stmt = c.prepare(&sql)?;
            let mapped = stmt.query_map(refs.as_slice(), |r| r.get::<_, String>(0))?;
            let mut anos: Vec<String> = mapped.flatten().collect();
            anos.sort_by(|a, b| {
                let an = a.chars().all(|c| c.is_ascii_digit());
                let bn = b.chars().all(|c| c.is_ascii_digit());
                match (bn, an) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    (true, true) => b.cmp(a),
                    _ => b.cmp(a),
                }
            });
            anos.dedup();
            Ok(anos)
        })
        .unwrap_or_default()
}

pub fn verificar_autor_em_cache(autor: &str) -> bool {
    conectar()
        .and_then(|c| {
            c.query_row(
                "SELECT 1 FROM autores_sincronizados WHERE autor = ?1",
                params![autor],
                |_| Ok(()),
            )
        })
        .is_ok()
}

pub fn autores_cache() -> Vec<(String, String)> {
    conectar()
        .and_then(|c| {
            let mut stmt = c.prepare("SELECT nome, url FROM autores_cache")?;
            let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            rows.collect()
        })
        .unwrap_or_default()
}

pub fn substituir_cache_autores(autores: &std::collections::HashMap<String, String>) {
    if let Ok(conn) = conectar() {
        let _ = conn.execute("DELETE FROM autores_cache", []);
        let stmt = conn
            .prepare("INSERT OR REPLACE INTO autores_cache (nome, url) VALUES (?1, ?2)");
        if let Ok(mut s) = stmt {
            for (n, u) in autores {
                let _ = s.execute(params![n, u]);
            }
        }
    }
}

pub fn autores_sincronizados() -> std::collections::HashSet<String> {
    conectar()
        .and_then(|c| {
            let mut stmt = c.prepare("SELECT autor FROM autores_sincronizados")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect()
        })
        .unwrap_or_default()
}

pub fn marcar_autor_sincronizado(autor: &str, url: &str) {
    if let Ok(conn) = conectar() {
        let _ = conn.execute(
            "INSERT OR REPLACE INTO autores_sincronizados (autor, url) VALUES (?1, ?2)",
            params![autor, url],
        );
    }
}

/// Chaves já cobertas pela indexação rápida (ex.: URL do índice de um autor,
/// "ebooks", "dicionario", "tematica").
pub fn indices_rapidos() -> std::collections::HashSet<String> {
    conectar()
        .and_then(|c| {
            let mut stmt = c.prepare("SELECT chave FROM indices_rapidos")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect()
        })
        .unwrap_or_default()
}

pub fn marcar_indice_rapido(chave: &str) {
    if let Ok(conn) = conectar() {
        let _ = conn.execute(
            "INSERT OR REPLACE INTO indices_rapidos (chave, em) VALUES (?1, datetime('now'))",
            params![chave],
        );
    }
}

/// Insere obras ignorando duplicatas (autor, titulo, url).
pub fn inserir_obras(linhas: &[(String, String, String, String)]) -> usize {
    if linhas.is_empty() {
        return 0;
    }
    let Ok(mut conn) = conectar() else { return 0 };
    let Ok(tx) = conn.transaction() else { return 0 };
    let mut n = 0;
    {
        let Ok(mut stmt) = tx.prepare(
            "INSERT OR IGNORE INTO obras (autor, titulo, ano, url, capa_url) VALUES (?1, ?2, ?3, ?4, '')",
        ) else {
            return 0;
        };
        for (a, t, an, u) in linhas {
            if stmt.execute(params![a, t, an, u]).unwrap_or(0) > 0 {
                n += 1;
            }
        }
    }
    let _ = tx.commit();
    n
}

pub fn contar(sql: &str) -> i64 {
    conectar()
        .and_then(|c| c.query_row(sql, [], |r| r.get(0)))
        .unwrap_or(0)
}

/// Obras já baixadas no disco (varre MIA-DOCS), com URL do banco quando existir.
pub fn obter_livros_baixados() -> Vec<(String, String, String, String, String)> {
    // (autor, titulo, ano, url, fmt)
    let mut livros = Vec::new();
    for fmt in paths::FORMATOS {
        let pasta = paths::pasta_formato(fmt);
        let Ok(entradas) = std::fs::read_dir(&pasta) else { continue };
        for e in entradas.flatten() {
            let nome = e.file_name().to_string_lossy().to_string();
            let ext = format!(".{}", fmt.to_lowercase());
            if !nome.to_lowercase().ends_with(&ext) {
                continue;
            }
            let base = nome[..nome.len() - ext.len()].to_string();
            let partes: Vec<&str> = base.splitn(3, " - ").collect();
            if partes.len() == 3 {
                let (autor, ano, titulo) = (partes[0], partes[1], partes[2]);
                let url = conectar()
                    .and_then(|c| {
                        c.query_row(
                            "SELECT url FROM obras WHERE autor = ?1 AND titulo = ?2 AND ano = ?3 LIMIT 1",
                            params![autor, titulo, ano],
                            |r| r.get::<_, String>(0),
                        )
                    })
                    .unwrap_or_default();
                livros.push((autor.to_string(), titulo.to_string(), ano.to_string(), url, fmt.to_string()));
            }
        }
    }
    livros
}

/// Recomendações de leitura baseadas nos livros já baixados (mesma lógica do Python).
pub fn recomendar_leituras(livros_baixados: &[(String, String, String, String, String)], limite: usize) -> Vec<Obra> {
    if livros_baixados.is_empty() {
        return Vec::new();
    }
    let autores_baixados: std::collections::HashSet<String> =
        livros_baixados.iter().map(|l| norm(&l.0)).collect();
    let urls_baixadas: std::collections::HashSet<String> =
        livros_baixados.iter().filter(|l| !l.3.is_empty()).map(|l| l.3.clone()).collect();

    let Ok(conn) = conectar() else { return Vec::new() };
    let mut recs: Vec<Obra> = Vec::new();
    let mut vistos = std::collections::HashSet::new();

    // pastas dos autores baixados (via autores_cache)
    let mut pastas = std::collections::HashSet::new();
    for autor_norm in &autores_baixados {
        if let Ok(mut stmt) = conn.prepare("SELECT url FROM autores_cache WHERE nome LIKE ?1 LIMIT 1") {
            let pat = format!("%{}%", autor_norm);
            if let Ok(url) = stmt.query_row(params![pat], |r| r.get::<_, String>(0)) {
                let pasta = base_dir_de(&url);
                let pasta = pasta.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
                if !pasta.is_empty() {
                    pastas.insert(norm(&pasta));
                }
            }
        }
    }

    // 1. mesma pasta de autor
    for pasta in &pastas {
        let like = format!("%/{}%", pasta);
        if let Ok(mut stmt) = conn.prepare(&format!(
            "SELECT DISTINCT id, autor, titulo, ano, url, capa_url FROM obras WHERE url LIKE ?1"
        )) {
            let mapped = stmt.query_map(params![like], |r| {
                let obra = row_para_obra(r)?;
                Ok((obra, ()))
            });
            if let Ok(rows) = mapped {
                for row in rows.flatten() {
                    let obra = row.0;
                    if !urls_baixadas.contains(&obra.url) && !obra.titulo.is_empty() && vistos.insert(obra.url.clone()) {
                        recs.push(obra);
                    }
                }
            }
        }
    }

    // 2. mesmo autor
    for autor_norm in &autores_baixados {
        if let Ok(mut stmt) = conn.prepare("SELECT DISTINCT autor FROM obras WHERE LOWER(autor) LIKE ?1 LIMIT 5") {
            let pat = format!("%{}%", autor_norm);
            let autores: Vec<String> = stmt
                .query_map(params![pat], |r| r.get(0))
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default();
            for autor_real in autores {
                if let Ok(mut s2) = conn.prepare(
                    "SELECT DISTINCT id, autor, titulo, ano, url, capa_url FROM obras WHERE autor = ?1",
                ) {
                    if let Ok(rows) = s2.query_map(params![autor_real], row_para_obra) {
                        for obra in rows.flatten() {
                            if !urls_baixadas.contains(&obra.url)
                                && !obra.titulo.is_empty()
                                && vistos.insert(obra.url.clone())
                            {
                                recs.push(obra);
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. mesmo ano, autores diferentes
    let anos: std::collections::HashSet<String> = livros_baixados
        .iter()
        .filter(|l| !l.2.is_empty() && l.2.chars().all(|c| c.is_ascii_digit()))
        .map(|l| l.2.clone())
        .collect();
    if !anos.is_empty() {
        let placeholders = vec!["?"; anos.len()].join(",");
        let sql = format!(
            "SELECT DISTINCT id, autor, titulo, ano, url, capa_url FROM obras WHERE ano IN ({}) LIMIT 60",
            placeholders
        );
        let mut stmt = conn.prepare(&sql).unwrap();
        let anos_vec: Vec<String> = anos.into_iter().collect();
        let params_dyn: Vec<&dyn rusqlite::ToSql> = anos_vec.iter().map(|a| a as &dyn rusqlite::ToSql).collect();
        if let Ok(rows) = stmt.query_map(params_dyn.as_slice(), row_para_obra) {
            for obra in rows.flatten() {
                if urls_baixadas.contains(&obra.url)
                    || obra.titulo.is_empty()
                    || autores_baixados.contains(&norm(&obra.autor))
                    || !vistos.insert(obra.url.clone())
                {
                    continue;
                }
                recs.push(obra);
            }
        }
    }

    recs.truncate(limite);
    recs
}