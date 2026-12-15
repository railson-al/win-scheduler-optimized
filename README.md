# WinSchedulerOptimized

> **English summary.** WinSchedulerOptimized is a script scheduler for Windows written in Rust. It registers, schedules, runs and monitors scripts (`.py`, `.bat`, `.cmd`, `.ps1`, `.exe`) with history and logs, without relying on Task Scheduler. A daemon, run in a console or as a Windows service, stores data in SQLite; a CLI and an egui desktop GUI talk to it over local IPC. The GUI has automated interface tests that run on Linux and in CI, and the Windows-specific parts are checked by Windows CI and a manual checklist. MIT licensed. Each release has a setup executable (`WinSchedulerOptimized-<version>-x64-setup.exe`) and a zip with PowerShell scripts, for servers without Rust. The detailed docs below are in Portuguese.

Agendador de scripts para Windows escrito em Rust: cadastra, agenda, executa e monitora
scripts (`.py`, `.bat`, `.cmd`, `.ps1`, `.exe`) com histórico e logs, sem depender do
Task Scheduler.

**Estado atual:** motor (fase 1), IPC local (leva 1), serviço do Windows (leva 2) e interface gráfica (leva 3)
prontos. O `daemon` roda em modo console, e o serviço `WinSchedulerOptimized` roda o mesmo daemon como serviço do
Windows. A CLI `win-scheduler-optimized` e a GUI `win-scheduler-optimized-gui` (egui) são clientes do daemon por IPC. A GUI tem
painel, histórico, configurações, editor de tarefas e logs, com testes de interface automáticos no Linux e no
CI. Ela ainda precisa ser validada numa janela real do Windows: o checklist está em *O que conferir no
Windows* abaixo, e o plano e o estado detalhado em `docs/PLANO-LEVA-3.md`.

O desenvolvedor trabalha no Linux, então as partes específicas do Windows (pipe, serviço, ACLs) não
puderam ser executadas localmente. Elas são checadas pelo CI do Windows e pelo checklist manual abaixo.

## Estrutura

| Crate | Papel |
|---|---|
| `crates/core` | Modelos, cálculo de agendamento, executor de processos, logs |
| `crates/storage` | SQLite: tarefas, histórico, retenção, configurações |
| `crates/ipc` | Protocolo (frames JSON), transporte (named pipe com ACL restrita a SYSTEM e Administradores; socket Unix no Linux) e cliente; não depende de SQLite |
| `crates/winsvc` | Plumbing do serviço Windows: dispatcher do SCM, instalação e remoção, permissões da pasta de dados. Vazio fora do Windows; não depende de SQLite |
| `crates/service` | Motor (agendador + execuções), servidor IPC e a CLI `win-scheduler-optimized` |
| `crates/gui` | A janela `win-scheduler-optimized-gui` (egui/eframe com wgpu). Cliente do daemon por IPC; não depende de SQLite |

## Compilar e testar no Windows

Requer [Rust](https://rustup.rs) e o *Visual Studio Build Tools* com a carga
**Desktop development with C++** (compila o SQLite embutido).

```powershell
cargo test --workspace
cargo build --release
```

Os executáveis ficam em `target\release\`: `win-scheduler-optimized.exe` (CLI e daemon) e `win-scheduler-optimized-gui.exe` (a janela).

### Debug ou release

| | `cargo build` (debug) | `cargo build --release` |
|---|---|---|
| Saída | `target\debug\` | `target\release\` |
| Compilação | rápida | bem mais lenta (`lto = "thin"`, `codegen-units = 1`) |
| Execução | lenta, sem otimização | rápida |
| Tamanho do `.exe` | grande, com símbolos | menor (`strip = true`) |
| `debug_assert!` e estouro de inteiro | checados (panic) | desligados |

Os dois perfis compilam o mesmo código, e um não atualiza o outro. Use **debug** no desenvolvimento e nos
testes (é o que o CI usa) e **release** para o uso de verdade e para medir desempenho. Todos os exemplos
deste README usam o release. O alvo `make service-reinstall` usa o debug.

Compilar não exige o serviço rodando. O serviço (ou o `daemon` em modo console) só é necessário para **usar** a
CLI e a GUI, que são clientes dele.

## Instalar num servidor (pacote pronto, sem Rust)

Baixe o `WinSchedulerOptimized-<versão>-x64-setup.exe` na página de
[Releases](https://github.com/railson-al/win-scheduler-optimized/releases) e execute-o. Ele pede elevação, instala e
inicia o serviço e cria o atalho no Menu Iniciar. Não usa PowerShell. O executável não é assinado, então o SmartScreen
pode avisar: *Mais informações* > *Executar assim mesmo*.

- **O que fica onde.** Os executáveis vão para `%ProgramFiles%\WinSchedulerOptimized`, e o serviço
  `WinSchedulerOptimized` aponta para essa cópia. Os dados ficam em `%ProgramData%\WinSchedulerOptimized`.
- **Outra pasta de dados.** Execute o setup com `/DATADIR="D:\dados"`.
- **Sem janelas (automação).** `/VERYSILENT /SUPPRESSMSGBOXES /LOG="C:\setup.log"`. O código de saída é 0 se deu certo.
- **Atualizar.** Feche a interface gráfica e execute o setup novo. Os dados e a pasta em uso são mantidos.
- **Vindo do ScriptRunner (nome antigo).** Execute o setup normalmente: ele remove o serviço, os programas e o atalho
  antigos e leva o banco e os logs. Uma pasta de dados escolhida na época continua no mesmo lugar. Scripts que chamam
  `scriptrunner.exe` ou definem `SCRIPTRUNNER_DATA_DIR` precisam usar `win-scheduler-optimized.exe` e
  `WIN_SCHEDULER_OPTIMIZED_DATA_DIR`.
- **Desinstalar.** Em *Configurações > Aplicativos instalados*. Os dados são mantidos; apague a pasta de dados à mão
  se não precisar mais deles.

### Alternativa: zip com scripts

O `WinSchedulerOptimized-<versão>-x64.zip` faz o mesmo por linha de comando, num terminal **elevado**:

```powershell
cd "C:\Temp\WinSchedulerOptimized-<versão>-x64"
Get-ChildItem | Unblock-File
powershell -ExecutionPolicy Bypass -File .\install.ps1                      # -DataDir D:\dados para outra pasta
powershell -ExecutionPolicy Bypass -File .\uninstall.ps1                    # -PurgeData apaga também os dados
```

Desinstale do mesmo jeito que instalou: pelo Windows se usou o setup, pelo `uninstall.ps1` se usou o zip.

Para publicar uma versão, veja [docs/RELEASE.md](docs/RELEASE.md). Para gerar os pacotes numa máquina de build, use
`.\installer\package.ps1` ou `make package` (no Windows, com o Inno Setup 6 instalado).

## Instalar numa máquina nova (`win-installer.bat`)

Com os pré-requisitos acima (Rust e Build Tools) e o repositório clonado, o `win-installer.bat` faz tudo para o
programa funcionar. Execute-o como administrador (botão direito, *Executar como administrador*):

```powershell
git clone https://github.com/railson-al/win-scheduler-optimized.git
cd win-scheduler-optimized
.\win-installer.bat
```

Ele confere se está elevado e se o `cargo` existe, compila o release e chama o `installer\install.ps1`, que copia
`win-scheduler-optimized.exe` e `win-scheduler-optimized-gui.exe` para `%ProgramFiles%\WinSchedulerOptimized`, remove uma instalação anterior do
serviço se houver (os dados são mantidos), instala e inicia o serviço `WinSchedulerOptimized`, cria o atalho no Menu Iniciar
e mostra o estado. Para **atualizar** depois de um `git pull`, execute-o de novo. Sem Rust instalado, use o pacote
pronto da seção anterior.

- Argumentos são repassados ao `install.ps1`, por exemplo `.\win-installer.bat -DataDir D:\win-scheduler-optimized\dados`.
- `set NO_PAUSE=1` antes de executar dispensa a espera de uma tecla no final (para automação).
- Depois da instalação, abra a GUI pelo Menu Iniciar (*WinSchedulerOptimized*) ou por
  `%ProgramFiles%\WinSchedulerOptimized\win-scheduler-optimized-gui.exe` (pede elevação), ou use a CLI em um terminal elevado, como
  em *Usar a CLI*.
- Os executáveis são copiados para `%ProgramFiles%\WinSchedulerOptimized`, então o serviço continua de pé mesmo que
  `target\` seja apagado. A GUI vai junto com a CLI.

## Usar a CLI

O `daemon` é o dono do banco e do agendador. Todos os outros comandos são clientes dele por IPC
(named pipe `\\.\pipe\win-scheduler-optimized` no Windows; socket em `<data_dir>/ipc/` no Linux). Sem o daemon
rodando, eles falham com uma mensagem clara. Use dois terminais:

```powershell
# Terminal 1: o daemon
$env:WIN_SCHEDULER_OPTIMIZED_DATA_DIR = "C:\wso-teste\data"   # onde ficam o banco e os logs
.\target\release\win-scheduler-optimized.exe daemon          # Ctrl+C para sair
```

```powershell
# Terminal 2: os comandos
$env:WIN_SCHEDULER_OPTIMIZED_DATA_DIR = "C:\wso-teste\data"
$wso = ".\target\release\win-scheduler-optimized.exe"

& $wso add "Backup" "C:\scripts\backup.py" --every 15m
& $wso add "Relatorio" "C:\scripts\rel.bat" --daily 08:30
& $wso add "Semanal" "C:\scripts\x.ps1" --weekly "mon,fri 09:30"
& $wso add "Cron" "C:\scripts\y.py" --cron "*/5 * * * 1-5" --timeout 60

& $wso list
& $wso run Backup          # executa agora, mostrando a saída
& $wso history             # histórico
& $wso logs <id-da-execucao>   # aceita o id completo ou um prefixo único
```

Outros comandos: `enable`, `disable`, `delete`.

## Usar a GUI

A GUI (`win-scheduler-optimized-gui.exe`) é só mais um cliente do daemon, como a CLI: precisa do serviço (ou de
`win-scheduler-optimized daemon`) rodando e mostra "daemon parado" enquanto ele não responde, reconectando sozinha quando
ele volta.

```powershell
.\target\release\win-scheduler-optimized-gui.exe      # ou duplo clique, ou `make gui` para compilar e abrir em debug
```

`make gui` usa `cargo run`, que não mostra o UAC: num terminal **sem** elevação o Windows recusa abrir o
executável (erro 740). No Windows, rode o `make gui` num terminal elevado.

- **Ela pede elevação (UAC) ao abrir.** O pipe do daemon só aceita SYSTEM e Administradores, porque quem fala
  com ele executa código como SYSTEM. Por isso o `.exe` carrega um manifesto `requireAdministrator`, e o Windows
  mostra o UAC antes da janela. Não há como abrir a GUI sem elevação; sem ela só veria "acesso negado".
- **Telas:** *Tarefas* (executar agora, parar, pausar a agenda, editar, duplicar, excluir, busca por nome),
  *Histórico* (filtros por tarefa, status e período, com páginas), a execução com o **log ao vivo** (filtro por
  origem com contagem, busca de texto com destaque, `Ctrl+F` para buscar, rolagem que acompanha o fim e para
  quando você sobe para ler, copiar o que está na tela ou uma linha, exportar o log completo) e *Configurações*. O editor de tarefa valida em tempo real e mostra as
  cinco próximas execuções da agenda.
- **Sem GPU, em RDP ou numa VM:** a janela é desenhada pelo `wgpu`, que cai para o adaptador de software do
  DirectX quando não há placa de vídeo. Nessas máquinas o desenho usa a CPU.
- **Capturas de tela:** ainda não incluídas. Precisam ser tiradas numa janela real do Windows (a GUI nunca foi
  vista numa tela fora dos testes automáticos).

## Instalar como serviço do Windows

Com o serviço instalado, o motor roda sem nenhuma sessão aberta e sobe com a máquina. Os comandos
abaixo exigem um terminal **elevado** (Executar como administrador):

```powershell
.\target\release\win-scheduler-optimized.exe service install     # cria o serviço, sem iniciar
.\target\release\win-scheduler-optimized.exe service start
.\target\release\win-scheduler-optimized.exe service status
.\target\release\win-scheduler-optimized.exe service stop
.\target\release\win-scheduler-optimized.exe service uninstall   # para, remove e mantém os dados
```

Para usar outra pasta de dados, passe `--data-dir` (ou `WIN_SCHEDULER_OPTIMIZED_DATA_DIR`) junto de `service install`.
O caminho fica gravado no serviço.

- **Conta: LocalSystem.** Os scripts rodam como SYSTEM, na sessão 0: nenhuma janela aparece para o
  usuário, não há unidades de rede mapeadas nem perfil do usuário (HKCU). O acesso à rede usa a conta
  da máquina. Isso vale para as tarefas comuns.
- **Tarefa na sessão do usuário logado.** Uma tarefa pode ser marcada para rodar na sessão de quem está
  logado, como um duplo clique daria: a janela aparece (um navegador com `headless=False`, por exemplo), com o
  perfil, o PATH e as variáveis do usuário. Na GUI é a caixa *Executar na sessão do usuário logado*; na CLI,
  `add --user-session`. Limites: precisa haver alguém logado quando a tarefa dispara (senão a execução falha
  com uma mensagem clara), com a tela bloqueada a janela abre atrás da tela de bloqueio, e roda como quem
  estiver logado, sem escolher outro usuário. Só funciona no Windows.
- **Quem fala com o pipe: só SYSTEM e Administradores.** Por isso `list`, `run` e os demais comandos
  precisam de terminal elevado. Sem elevação, a CLI pede para executar como Administrador.
- **Dados e logs.** A pasta padrão é `%ProgramData%\WinSchedulerOptimized`. Ela fica restrita a SYSTEM e
  Administradores na instalação, e essa permissão é reaplicada a cada partida do serviço. O banco é
  `<data_dir>\win-scheduler-optimized.db` e os logs de execução ficam em `<data_dir>\logs`. Os logs do serviço ficam em
  `<data_dir>\service\win-scheduler-optimized-service.<data>.log` (um arquivo por dia, 14 mantidos). Falhas antes
  de o log existir vão para `<data_dir>\startup-error.log`.
- **Falhas e reinício.** Se o serviço cair, o SCM o reinicia após 5 s, 30 s e 60 s. A contagem volta a
  zero depois de um dia sem falhas. O início é automático (sem atraso, para ocupar o nome do pipe antes
  de qualquer outro processo), e ao desligar a máquina o serviço tem 30 s de pré-desligamento para
  parar os scripts.
- **Onde fica o executável.** `service install` copia o `win-scheduler-optimized.exe` para `%ProgramFiles%\WinSchedulerOptimized` e registra
  essa cópia, porque o serviço roda como SYSTEM e uma pasta gravável por usuário comum (Downloads,
  `target\`) permitiria trocar o programa. Se o `win-scheduler-optimized-gui.exe` estiver na mesma pasta, ele também é copiado.
  `service uninstall` remove as duas cópias.
- **Pasta de dados pré-existente.** Qualquer usuário pode criar pastas em `%ProgramData%`. Por isso o
  `install` e cada partida do serviço **recusam** uma pasta de dados que já exista e não pertença a SYSTEM
  ou Administradores (ou que seja um link, ou contenha arquivos de outro dono), em vez de tentar "consertar".
  Se isso acontecer, apague ou mova a pasta e instale de novo.
- **Atualizar o executável.** Rode `service uninstall` e depois `service install` com o novo `.exe`. Os
  dados são mantidos.
- **`win-scheduler-optimized daemon` no Windows** também exige um terminal elevado: ele aplica as mesmas permissões
  à pasta de dados e usa o mesmo pipe restrito a Administradores.
- **Modo console não se mistura com o serviço.** `win-scheduler-optimized daemon` é para máquinas em que o serviço
  **não** está instalado. Quando ele está instalado, a CLI só conversa com o processo que é o próprio
  serviço. Se o serviço estiver parado, a CLI diz que o daemon não está rodando, em vez de conectar a
  outro processo.

## O que conferir no Windows

- `.bat` em caminho com espaços; acentos na saída (cp850).
- `-ExecutionPolicy Bypass` em `.ps1`.
- Timeout/stop encerra o script **e os filhos** (Job Object); nenhuma janela de console aparece.
- `daemon` dispara 1 execução por slot, sem duplicatas; slots perdidos viram `skipped (missed…)`.

Checklist manual do serviço (só dá para confirmar no Windows):

1. `win-scheduler-optimized service install` num terminal elevado cria o serviço `WinSchedulerOptimized`: LocalSystem, início
   automático, com descrição, apontando para a cópia em `%ProgramFiles%\WinSchedulerOptimized`. Sem elevação, falha
   logo no começo e não deixa nada para trás.
2. `win-scheduler-optimized service start` leva o serviço a *Running* em menos de 30 s, e `win-scheduler-optimized list` (elevado)
   responde.
3. `win-scheduler-optimized list` num terminal **sem elevação** falha com mensagem pedindo Administrador, e não com um
   erro de sistema solto.
4. `taskkill /F` no processo do serviço: o SCM o reinicia, e a execução que estava rodando fica `interrupted`.
5. `win-scheduler-optimized service stop` encerra os scripts em andamento e o serviço chega a *Stopped* sem estourar o
   `wait_hint`.
6. Reiniciar a máquina: o serviço sobe sozinho, e tarefas agendadas disparam sem nenhum usuário logado.
   Slots perdidos viram `skipped (missed…)`.
7. Um usuário comum não lê `%PROGRAMDATA%\WinSchedulerOptimized` (sem acesso ao banco nem aos logs).
8. Um `.bat` com acentos na saída aparece certo no log, e nenhuma janela surge na sessão do usuário.
9. Com o serviço parado, `list` diz que o serviço não está rodando. Com um processo qualquer ocupando o nome
   do pipe, a CLI recusa conectar.
10. `win-scheduler-optimized service uninstall` remove o serviço e mantém a pasta de dados.

Checklist manual da GUI (só dá para confirmar no Windows; os testes automáticos desenham as telas em memória,
sem janela, sem GPU e sem o UAC):

1. Abrir `win-scheduler-optimized-gui.exe` por duplo clique: o UAC aparece e, depois de aceitar, a janela abre.
2. A janela também abre numa sessão RDP e numa VM sem GPU (valida o uso do `wgpu`).
3. Com o serviço parado, a barra mostra "daemon parado"; ao iniciar o serviço, a GUI reconecta sozinha e a lista
   aparece.
4. Criar uma tarefa `.bat` com caminho com espaços e agenda de 1 minuto: aparece no painel, dispara sozinha, e o
   log mostra os acentos corretamente.
5. Executar agora e acompanhar o log ao vivo: as linhas chegam enquanto o script roda, sem travar a janela.
6. Parar uma execução longa pela GUI: o status vira `interrupted`.
7. Abrir a GUI duas vezes: as duas recebem os eventos de uma execução disparada por uma delas.
8. Reiniciar o serviço com a GUI aberta: ela recupera a conexão e refaz a lista.
9. Exportar o log de uma execução grande (mais de 8 MiB) para arquivo, completo.
10. Mudar o limite de concorrência em Configurações e confirmar que vale sem reiniciar.
11. DPI alto (150% e 200%) e tela secundária: texto legível, nada cortado.
12. No painel, **Excluir** abre a confirmação e só a confirmação apaga a tarefa (um bug que impedia a janela de
    abrir foi encontrado e corrigido pelos testes de interface; vale conferir na janela real).
13. Os botões *Escolher arquivo* e *Escolher pasta* do editor e o *Exportar* do log abrem o diálogo do Windows
    (nenhum teste automático os clica, porque abririam um diálogo de verdade).
14. Log de uma execução longa (dezenas de milhares de linhas): buscar (`Ctrl+F`), limpar com `Esc`, subir com a
    roda do mouse durante a execução (o log para de descer e aparece *Ir para o fim (N novas)*), `Ctrl+End` e
    `Ctrl+Home`, clique direito numa linha para *Copiar linha*, tema claro e escuro (a faixa de fundo das linhas de
    erro e o destaque da busca devem ter contraste), janela estreita e larga. Anotar o tempo de resposta da busca
    e da rolagem (no Linux, a medição de 200 mil linhas está em `a_full_log_is_searched_and_drawn_in_a_frame_or_two`).

## Integração contínua e versão do Rust

- O CI (GitHub Actions) roda `cargo fmt --check`, `cargo clippy -D warnings` e `cargo test` em Ubuntu e Windows.
- Um job `windows service` no Windows instala o serviço, inicia, roda `list` e um `.bat` pelo IPC, confere as
  permissões da pasta de dados, para e remove o serviço (com limpeza em `always()`).
- O runner é administrador, então esse job não detecta erro de permissão para usuário comum. Por isso existe o
  item 3 do checklist manual (terminal sem elevação).
- Dois passos extras no job `test`: um confere que a GUI **não** puxa `rusqlite` fora dos testes
  (`cargo tree -p win-scheduler-optimized-gui -e normal,build`), e, no Windows, que só o `win-scheduler-optimized-gui.exe` embute o
  manifesto `requireAdministrator` (nem a CLI nem os executáveis de teste, que falhariam com o erro 740 para quem
  não está elevado). O runner é elevado, então só essa checagem de bytes percebe um manifesto em lugar errado.
- Os testes de interface (`crates/gui/tests/ui.rs`, `egui_kittest`) rodam em memória, sem GPU, e navegam pela
  árvore de acessibilidade: achar o botão pelo rótulo, clicar, digitar. O que um clique pede (um comando ao
  daemon ou uma mudança de tela) é lido do resultado da tela.
- A toolchain é fixada em `rust-toolchain.toml` (Rust 1.99.1); o mínimo suportado é 1.88, por causa da edition 2024 e de let-chains.
- Os planos de desenvolvimento estão em `docs/PLANO-LEVA-0-1.md` (levas 0 e 1) `docs/PLANO-LEVA-2.md` (serviço do Windows) e `docs/PLANO-LEVA-3.md` (interface gráfica).

## Desenvolvimento no Linux

Tudo que é portátil compila e testa no Linux (`cargo test --workspace`). O código específico
de Windows fica atrás de `cfg(windows)`; para checá-lo:

```bash
rustup target add x86_64-pc-windows-gnu
cargo check -p win-scheduler-optimized-core --target x86_64-pc-windows-gnu --all-targets
```

O `Makefile` reúne esses comandos e funciona no Linux e no Windows (no Windows as receitas rodam pelo `cmd.exe`,
sem precisar de `sh` nem `awk`). `make` lista os alvos; os principais são `make ci` (formatação, clippy e testes,
como o CI; no Linux inclui também o clippy do código Windows), `make daemon` e `make wso ARGS="list"` (daemon e CLI
com uma pasta de dados de desenvolvimento) e `make gui`. No Windows, em terminal elevado, `make service-reinstall`
compila (em debug), reinstala o serviço com o novo `.exe` e o inicia. Para o release, use o `win-installer.bat`.
