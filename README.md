# MIA Launcher

[![Última versão](https://img.shields.io/github/v/release/JooJinT3/mia-launcher-rs?label=vers%C3%A3o&color=D00000)](https://github.com/JooJinT3/mia-launcher-rs/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/JooJinT3/mia-launcher-rs/total?label=downloads&color=FFC400)](https://github.com/JooJinT3/mia-launcher-rs/releases)

Launcher desktop para baixar e organizar o acervo do **Marxists Internet Archive (MIA)** em português.

Feito em Rust com `eframe`/`egui`, funciona como aplicativo portátil no Windows: os livros, capas e configurações ficam em pastas ao lado do executável.

## ⬇ Baixar

### [Baixar a versão mais recente para Windows (.exe)](https://github.com/JooJinT3/mia-launcher-rs/releases/download/v1.0.5/mia-launcher-rs-1.0.5.exe)

- Não precisa instalar: baixe, coloque em uma pasta e execute.
- O nome do `.exe` inclui a versão (ex.: `mia-launcher-rs-1.0.5.exe`).
- Histórico de versões: [Releases](https://github.com/JooJinT3/mia-launcher-rs/releases).
- Depois de abrir, o próprio app verifica atualizações em **Configurações → Atualizações**.

## Recursos

- Catálogo do MIA com busca por autor, título e ano — tolerante a acentos,
  artigos ("o", "de") e palavras parciais.
- **Índice rápido de títulos**: baixa os índices dos autores, eBooks, dicionário
  e seções temáticas sem fazer a sincronização completa. Em uma instalação nova
  ele roda sozinho em segundo plano; também pode ser iniciado em **Indexar acervo**.
- Sincronização completa do acervo com o site (retomável).
- Download em **PDF, EPUB, DOCX ou DOC**; menu de contexto na capa para baixar
  ou converter em outro formato.
- Seletor de **formato global de download** na barra lateral.
- Capas geradas automaticamente com título, autor e ano.
- Envio de livros para o **Kindle** por USB (quando conectado) ou por e-mail (SMTP).
- Verificação de atualizações pelo **GitHub Releases**, com download atômico
  (`.part` → `.new`) e aplicação no próximo início.
- Tema escuro nas cores da **UJR** (vermelho, dourado, preto e creme).

## Como usar

1. Baixe o `.exe` da versão desejada (ex.: `mia-launcher-rs-1.0.5.exe`) (ou use o arquivo em `dist/`).
2. Coloque o executável em uma pasta de sua preferência.
3. Execute. Na primeira vez, o app cria:
   - `MIA-DADOS/` — banco de dados, configurações e capas.
   - `MIA-DOCS/` — livros baixados, separados por formato.
4. Escolha o formato desejado na barra lateral, em **FORMATO DE DOWNLOAD**.
5. Clique na capa de um livro para baixar (ou abrir, se já existir).

### Kindle

Clique em **Kindle** na barra lateral e preencha:

- e-mail do Kindle (`@kindle.com`);
- e-mail remetente e senha de app do provedor;
- servidor SMTP e porta.

Depois de baixar um livro, o botão **kindle** aparece abaixo da capa. Se um
Kindle estiver conectado por USB, o app copia o arquivo direto para
`documents/`; caso contrário, envia por e-mail.

### Busca e índice

A busca global procura em título, autor e ano. Ela aceita pedaços de palavra
("revolu" encontra "Revolução") e ignora acentos e palavras vazias.

O catálogo local é alimentado por duas operações:

- **Indexar acervo** (rápido): percorre os índices dos autores, a coleção de
  eBooks, o dicionário político e as seções temáticas. Não baixa o texto das
  obras; só registra títulos e links. É retomável e roda automaticamente uma
  vez quando o banco está pequeno.
- **Sincronizar** (completo): varre as páginas de cada autor e resolve títulos
  que não estavam nos índices. Pode demorar; é cancelável.

Pela linha de comando, o índice rápido pode ser gerado sem abrir a interface:

```powershell
mia-launcher-rs.exe --index
mia-launcher-rs.exe --busca "estado e revolucao"
mia-launcher-rs.exe --sugestoes "capital"
```

O `--busca` usa o mesmo ranqueamento da interface e o `--sugestoes` mostra o
que apareceria no dropdown de títulos; ambos servem para conferir se um título
está no acervo.

## Compilar

Requisitos: [Rust](https://rustup.rs/) estável (edition 2024) e Windows 10/11.

```powershell
cargo build --release
```

O executável fica em `target/release/mia-launcher-rs.exe`.

A versão do `Cargo.toml` é gravada automaticamente nos metadados do `.exe`
(`build.rs`) e usada pela verificação de atualizações.

## Publicar uma atualização

O app consulta `https://api.github.com/repos/JooJinT3/mia-launcher-rs/releases/latest`.
Para publicar uma nova versão:

1. Atualize `version` em `Cargo.toml`.
2. Crie e envie uma tag:

```powershell
git tag v1.0.5
git push origin v1.0.5
```

O workflow em `.github/workflows/release.yml` compila o `.exe` em um runner
Windows e publica automaticamente no GitHub Releases. O workflow
`.github/workflows/ci.yml` roda `cargo test` e `cargo build` em cada push/PR.
Se o repositório tiver outro nome, ajuste `REPO_PADRAO` em `src/updater.rs`.

## Testar a verificação de atualizações

O app verifica atualizações **sempre pelo repositório oficial**
(`https://github.com/JooJinT3/mia-launcher-rs`). Em **Configurações →
Atualizações** o repositório aparece como link somente leitura, e o campo
salvo em `ui_config.json` é normalizado para o repositório oficial.

Há também um repositório separado só para testes, com uma release fictícia
`v9.9.9`: <https://github.com/JooJinT3/mia-launcher-rs-test>.

Pela linha de comando (para desenvolvimento):

```powershell
mia-launcher-rs.exe --check-update JooJinT3/mia-launcher-rs-test
```

Saída esperada: `RESULTADO: ATUALIZAÇÃO DISPONÍVEL`.

O passo a passo completo está em [TESTE_ATUALIZACAO.md](TESTE_ATUALIZACAO.md).

## Estrutura

```
src/
  main.rs        entrada, CLI, aplicação da atualização no startup
  app.rs         interface, cards, barra lateral e janelas
  model.rs       estruturas compartilhadas (cards e mensagens)
  theme.rs       paleta e persistência do tema
  config.rs      configurações JSON
  converter.rs   geração de PDF/EPUB/DOCX/DOC
  covers.rs      geração das capas
  credentials.rs senha SMTP no cofre do sistema
  db.rs          banco SQLite
  http.rs        requisições com retry
  kindle.rs      envio por SMTP / USB
  paths.rs       pastas portáveis
  site.rs        scraping, sincronização e índice rápido
  som.rs         bipes de conclusão
  text.rs        normalização, busca e títulos
  updater.rs     consulta/download de novas versões no GitHub
  works.rs       download e conversão
```
