# Teste de atualização

O app baixa o `.exe` da release mais recente do GitHub e aplica a troca na
próxima abertura. No Windows o executável em uso não pode ser sobrescrito, mas
pode ser renomeado — é isso que o `main.rs` faz:

1. valida o cabeçalho `MZ` do `.new`;
2. renomeia o executável atual para `.old`;
3. move o `.new` para o nome original;
4. se o passo 3 falhar, devolve o `.old` ao lugar (rollback).

O download é gravado em `.part` e só vira `.new` no fim, então um download
interrompido não é aplicado por engano.

## Pelo aplicativo

O app verifica atualizações sempre pelo repositório oficial
(`JooJinT3/mia-launcher-rs`), exibido como link somente leitura em
**Configurações → Atualizações**. Qualquer valor antigo salvo em
`github_repo` (`ui_config.json`) é ignorado e regravado como o oficial.

Com a release oficial atual, o resultado esperado é **já está na versão mais
recente**. Para testar o fluxo de download/aplicação, use os passos de
verificação manual abaixo.

## Pela linha de comando

O repositório de teste fictício (`v9.9.9`) continua disponível apenas para
desenvolvimento, passado explicitamente como argumento:

```powershell
mia-launcher-rs.exe --check-update JooJinT3/mia-launcher-rs-test
```

Saída esperada: `RESULTADO: ATUALIZAÇÃO DISPONÍVEL`.

## Verificação manual no Windows

Para simular sem depender do GitHub:

1. Compile normalmente (`cargo build --release`).
2. Copie `mia-launcher-rs.exe` para uma pasta de teste.
3. Copie o mesmo `.exe` ao lado dele com o nome `mia-launcher-rs.exe.new`
   (renomeie uma cópia válida).
4. Execute o `.exe` original. Ele deve renomear o antigo para `.old`, mover o
   `.new` para o nome original e subir a nova instância.
5. Confirme que `mia-launcher-rs.exe.old` foi removido na abertura seguinte e
   que o `.exe` atualizado continua funcionando.

Para testar um download corrompido, crie um `.new` com conteúdo qualquer: o
app deve descartá-lo sem trocar o executável.
