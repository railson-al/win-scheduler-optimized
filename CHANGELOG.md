# Changelog

Cada versão tem uma seção `## X.Y.Z`, e o texto dela vira as notas do GitHub Release. Mudanças ainda não
lançadas ficam em `## Não lançado`. O processo está em [docs/RELEASE.md](docs/RELEASE.md).

## Não lançado

## 0.2.0

- Novo instalador executável, `WinSchedulerOptimized-<versão>-x64-setup.exe`: instala e atualiza sem PowerShell nem
  mudança na política de execução, e aparece em *Aplicativos instalados* para desinstalar.
- Atualizar mantém a pasta de dados que a instalação já usa. Antes, era preciso repetir `-DataDir` a cada
  atualização.
- Com a interface gráfica aberta, o instalador para e avisa antes de alterar qualquer coisa.
- Novo comando `win-scheduler-optimized service setup`, usado pelos dois instaladores.

## 0.1.0

- Primeira versão publicada, já com o nome WinSchedulerOptimized (antes, ScriptRunner). O instalador migra uma
  instalação antiga. Scripts que chamam `scriptrunner.exe` ou definem `SCRIPTRUNNER_DATA_DIR` precisam passar a usar
  `win-scheduler-optimized.exe` e `WIN_SCHEDULER_OPTIMIZED_DATA_DIR`.
