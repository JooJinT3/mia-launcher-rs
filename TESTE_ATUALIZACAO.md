# Protocolo de teste de atualização

Este documento descreve como testar a verificação de atualizações sem publicar uma versão real.

## Ambiente de teste

- Repositório de teste: <https://github.com/JooJinT3/mia-launcher-rs-test>
- Release fictícia: `v9.9.9`
- Versão compilada atual do app: `1.0.0`
- Como `v9.9.9` é maior que `1.0.0`, o app deve acusar atualização disponível.

## Teste pela interface

1. Abra o app.
2. Clique em **Configurações** na barra lateral.
3. Role até a seção **ATUALIZAÇÕES**.
4. No campo **Repositório**, informe `JooJinT3/mia-launcher-rs-test`.
5. Clique em **Verificar atualizações**.
6. Resultado esperado:
   - mensagem **Nova versão disponível: v9.9.9**;
   - botão **Abrir página da release**, que deve abrir:
     `https://github.com/JooJinT3/mia-launcher-rs-test/releases/tag/v9.9.9`.
7. Feche e abra o app novamente: o repositório de teste deve continuar salvo após clicar em **Aplicar**.
8. Ao terminar, troque o repositório de volta para `JooJinT3/mia-launcher-rs` e clique em **Aplicar**.

## Teste pela linha de comando

No PowerShell, na pasta do executável:

```powershell
.\mia-launcher-rs.exe --check-update JooJinT3/mia-launcher-rs-test
```

Saída esperada:

```
Repositório: JooJinT3/mia-launcher-rs-test
Versão atual: 1.0.0
Última release: v9.9.9
Página: https://github.com/JooJinT3/mia-launcher-rs-test/releases/tag/v9.9.9
RESULTADO: ATUALIZAÇÃO DISPONÍVEL
```

Códigos de saída:

| Código | Significado |
|---|---|
| `0` | Atualização disponível |
| `1` | Falha na consulta (rede, repositório inválido etc.) |
| `2` | Já está na versão mais recente |

Teste do repositório real:

```powershell
.\mia-launcher-rs.exe --check-update JooJinT3/mia-launcher-rs
```

Resultado esperado enquanto a versão publicada for `v1.0.0`:

```
RESULTADO: já está na versão mais recente
```

## Limpeza

O repositório de teste pode ficar publicado permanentemente: ele não interfere no repositório principal nem nos usuários do app. Nenhuma release real é criada nele.
