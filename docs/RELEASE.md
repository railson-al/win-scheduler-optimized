# Como publicar uma versão

Uma versão é uma tag `vX.Y.Z` num commit da `main`. O envio da tag dispara o `release.yml`, que faz o resto.

## Passo a passo

1. **Abra um PR** com a versão nova:
   - em `Cargo.toml`, mude `version` em `[workspace.package]` (é o único lugar);
   - rode `cargo check`, para atualizar o `Cargo.lock`;
   - no `CHANGELOG.md`, troque `## Não lançado` por `## X.Y.Z` e abra uma seção `## Não lançado` vazia acima.
2. **Ensaie** (recomendado se o instalador mudou): `gh workflow run release.yml --ref <branch>` gera e testa tudo, sem
   publicar. Os arquivos ficam nos *artifacts* da execução.
3. **Faça o merge** com o CI verde.
4. **Crie a tag** no commit da `main`:
   ```bash
   git switch main && git pull
   git tag -a vX.Y.Z -m "WinSchedulerOptimized vX.Y.Z"
   git push origin vX.Y.Z
   ```
5. **Confira** o Release quando o workflow terminar.

## Qual número usar

Enquanto a versão for `0.y.z`: aumente `y` para novidades e para mudanças que quebram algo, e `z` só para correções.
Use sempre três números, sem sufixo (`-rc.1`, por exemplo): o instalador do Windows não os aceita.

## O que o workflow faz

| Etapa | O que garante |
|---|---|
| `check` | A tag é igual à versão do `Cargo.toml`, o commit está na `main` e o `CHANGELOG.md` tem as notas |
| `package` | Testes passam; gera o `.zip`, o `-setup.exe` e um `.sha256` para cada um (`installer/package.ps1`) |
| `smoke` | Num Windows limpo, para o zip e para o setup: instalar, atualizar com o serviço rodando, migrar do ScriptRunner, recusar com a janela aberta e desinstalar (`installer/smoke-test.ps1`) |
| `publish` | Cria o GitHub Release com os arquivos e as notas. Só roda com tag, e só se tudo acima passou |

## Se algo falhar

- **Antes do `publish`:** nada foi publicado. Corrija na `main`, apague a tag
  (`git push --delete origin vX.Y.Z && git tag -d vX.Y.Z`) e crie-a de novo no commit corrigido. Se foi só uma falha
  passageira do runner, basta reexecutar o workflow.
- **Depois de publicado:** não troque os arquivos nem mova a tag. Publique uma versão de correção.

## Assinatura digital

Os executáveis não são assinados. Ao abrir o setup baixado da internet, o Windows SmartScreen pode mostrar "O Windows
protegeu o computador"; o caminho é *Mais informações* > *Executar assim mesmo*. Só um certificado de assinatura de
código resolve isso.
