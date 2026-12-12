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

1. Abra **Configurações → Atualizações**.
2. Troque o **Repositório** para `JooJinT3/mia-launcher-rs-test`.
3. Clique em **Verificar atualizações**.
4. Resultado esperado: **Nova versão disponível: v9.9.9**.
5. Clique em **Baixar**, aguarde 100% e clique em **Reiniciar e atualizar**.
6. Na abertura seguinte o app deve aplicar o `.new`; a tag aplicada fica em
   `MIA-DADOS/ui_config.json` (`update_aplicado_tag`) para não repetir o aviso.
7. Depois do teste, volte o repositório para `JooJinT3/mia-launcher-rs`.

## Pela linha de comando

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
