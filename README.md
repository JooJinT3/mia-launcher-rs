# MIA Launcher

[![Última versão](https://img.shields.io/github/v/release/JooJinT3/mia-launcher-rs?label=vers%C3%A3o&color=D00000)](https://github.com/JooJinT3/mia-launcher-rs/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/JooJinT3/mia-launcher-rs/total?label=downloads&color=FFC400)](https://github.com/JooJinT3/mia-launcher-rs/releases)

Launcher desktop para baixar e organizar o acervo do **Marxists Internet Archive (MIA)** em português.

Feito em Rust com `eframe`/`egui`, funciona como aplicativo portátil no Windows: os livros, capas e configurações ficam em pastas ao lado do executável.

## ⬇ Baixar

### [Baixar a versão mais recente para Windows (.exe)](https://github.com/JooJinT3/mia-launcher-rs/releases/latest/download/mia-launcher-rs.exe)

- Não precisa instalar: baixe, coloque em uma pasta e execute.
- O link sempre aponta para o `.exe` da release mais recente.
- Histórico de versões: [Releases](https://github.com/JooJinT3/mia-launcher-rs/releases).
- Depois de abrir, o próprio app verifica atualizações em **Configurações → Atualizações**.

## Recursos

- Catálogo completo do MIA com busca por autor, título e ano.
- Sincronização do acervo com o site.
- Download em **PDF, EPUB, DOCX ou DOC**.
- Seletor de **formato global de download** na barra lateral.
- Capas geradas automaticamente com título, autor e ano.
- Envio de livros para o **Kindle** por e-mail (SMTP).
- Verificação de atualizações pelo **GitHub Releases**.
- Tema escuro nas cores da **UJR** (vermelho, dourado, preto e creme).

## Como usar

1. Baixe o `mia-launcher-rs.exe` (ou use o arquivo em `dist/`).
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

Depois de baixar um livro, o botão **kindle** aparece abaixo da capa.

## Compilar

Requisitos: [Rust](https://rustup.rs/) estável (edition 2024) e Windows 10/11.

```powershell
cargo build --release
```

O executável fica em `target/release/mia-launcher-rs.exe`.

## Publicar uma atualização

O app consulta `https://api.github.com/repos/JooJinT3/mia-launcher-rs/releases/latest`.
Para publicar uma nova versão:

1. Atualize `version` em `Cargo.toml`.
2. Crie e envie uma tag:

```powershell
git tag v1.0.1
git push origin v1.0.1
```

O workflow em `.github/workflows/release.yml` compila o `.exe` e publica automaticamente no GitHub Releases.
Se o repositório tiver outro nome, ajuste `REPO_PADRAO` em `src/updater.rs`.

## Testar a verificação de atualizações

Há um repositório separado só para testes, com uma release fictícia `v9.9.9`:
<https://github.com/JooJinT3/mia-launcher-rs-test>

Pelo app:

1. Abra **Configurações → Atualizações**.
2. No campo **Repositório**, use `JooJinT3/mia-launcher-rs-test`.
3. Clique em **Verificar atualizações**.
4. Resultado esperado: **Nova versão disponível: v9.9.9**.
5. Depois do teste, volte o campo para `JooJinT3/mia-launcher-rs`.

Pela linha de comando:

```powershell
mia-launcher-rs.exe --check-update JooJinT3/mia-launcher-rs-test
```

Saída esperada: `RESULTADO: ATUALIZAÇÃO DISPONÍVEL`.

O passo a passo completo está em [TESTE_ATUALIZACAO.md](TESTE_ATUALIZACAO.md).

## Estrutura

```
src/
  app.rs         interface, cards, barra lateral e janelas
  covers.rs      geração das capas
  db.rs          banco SQLite
  http.rs        requisições com retry
  kindle.rs      envio por SMTP / USB
  paths.rs       pastas portáveis
  updater.rs     consulta de novas versões no GitHub
  works.rs       download e conversão
```
