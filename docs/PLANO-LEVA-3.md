# Plano de desenvolvimento: Leva 3 (interface gráfica)

Contexto: motor, IPC local e serviço do Windows (levas 0 a 2) estão prontos e commitados. A CLI `win-scheduler-optimized` já é
cliente do daemon por IPC. Falta a GUI: um painel para cadastrar, agendar, executar e monitorar scripts sem
digitar comandos. A GUI é **só mais um cliente** do daemon, usando o mesmo `win-scheduler-optimized-ipc::client::Client`.

Legenda de responsável:
- **Haiku**: subtarefa mecânica ou de pesquisa, com especificação fechada. Eu reviso antes de integrar.
- **Sonnet**: desenho, concorrência, `unsafe` e integração, onde um erro sutil custa caro.

Tamanhos: S (menos de 1 hora), M (algumas horas), L (um dia ou mais).

---

## Decisões

Tomadas pelo usuário:

- **Escopo completo na v1:** painel de tarefas, criar e editar tarefa com agenda, histórico, visualizador de log ao
  vivo e configurações. Tudo o que o protocolo e a CLI já oferecem.
- **Sem ícone de bandeja na v1.** Janela comum. O serviço já roda sem sessão aberta, então a GUI é um painel que se
  abre quando preciso.
- **Binário separado** (`win-scheduler-optimized-gui`), sem SQLite, falando só com o crate `ipc`. O `win-scheduler-optimized.exe` e o
  serviço não carregam dependência gráfica.
- **Idioma:** pt-BR, com os textos numa tabela central, para acrescentar inglês depois sem refatorar.

Já decidida antes e que vale aqui (D6 da leva 2): o pipe só aceita SYSTEM e Administradores, então **a GUI exige
elevação (UAC)**. Nada de afrouxar o pipe para usuário comum, pois quem alcança o pipe executa código como SYSTEM.

Assumidas por mim (me avise se discordar):

- **D13. Framework: `egui` com `eframe` 0.37.0** (confirmado na 3.1). Ela exige Rust 1.95 e o workspace declara 1.88,
  então o crate `gui` declara o próprio `rust-version = "1.95"`. A toolchain fixada (1.99.1) cobre isso; o mínimo só
  importa a quem compilar com um compilador mais antigo. A 0.33.3 caberia nos 1.88, mas o Cargo só a escolhia por
  causa do filtro de MSRV. O `rfd` 0.18 (seletor de arquivo da 3.6) exige 1.92, o que também cabe.
- **D14. Backend gráfico: `wgpu`. DECIDIDA pelo spike da 3.1 (12/11/2026), numa máquina Windows sem GPU.** O
  `wgpu` abriu pelo DX12 com o adaptador de software do Windows ("Microsoft Basic Render Driver", tipo `Cpu`); o
  `glow` falhou com "egui_glow requires opengl 2.0+". Confirma o risco que eu tinha anotado de memória: o OpenGL
  não existe onde um agendador costuma rodar (RDP, VM de servidor). O `Cargo.toml` do `gui` tem só `wgpu`. Efeito
  a vigiar: nessas máquinas a interface é desenhada pela CPU, então o log com muitas linhas (3.8) merece medição.
- **D15. Elevação por manifesto:** o `.exe` da GUI embute um manifesto `requestedExecutionLevel =
  requireAdministrator`, para o Windows pedir UAC ao abrir. Sem isso, o usuário vê o erro de acesso negado do pipe,
  que a CLI já traduz para "execute como Administrador". No Linux (desenvolvimento) não há manifesto.
- **D16. Threads:** a UI do egui é síncrona e roda na thread principal. Um runtime tokio vive em outra thread e
  segura o `Client`. A UI manda comandos por um canal; o backend devolve resultados e eventos por outro, e chama
  `ctx.request_repaint()` ao receber algo. A UI **nunca espera** uma chamada IPC.
- **D17. A tela mostra o que o daemon diz, sem estado próprio duplicado.** Depois de `Subscribe`, cada
  `TasksChanged` ou `ExecutionChanged` atualiza a lista; `Resync` ou `Lagged` refazem a consulta inteira, como o
  contrato do cliente manda. Se a conexão cai, a GUI entra num laço de reconexão com recuo (1 s até 10 s) e mostra
  "daemon parado" com o motivo, sem fechar.
- **D18. Horários em local.** O daemon fala UTC; a GUI converte para o fuso da máquina na exibição (`chrono::Local`).
  A prévia das próximas execuções usa `Schedule::next_after` do `core`, sem pedir nada ao daemon.
- **D19. Lógica fora do egui.** Estado, filtros, validação do formulário e formatação ficam em módulos puros,
  testáveis sem janela. As telas só desenham.
- **D20. Caminho dos dados compartilhado.** A função que resolve a pasta de dados está hoje privada em
  `service/src/main.rs`. Vai para o `core` (ou `ipc`), para a CLI e a GUI usarem a mesma.

---

## Pré-requisitos no protocolo (leva 3.0)

`PLANO-LEVA-0-1.md` já dizia que P1, P2, P3 e P6 devem ser resolvidas **antes** da GUI. Cada uma bloqueia uma tela:

| # | Pendência | Por que bloqueia a GUI | Proposta |
|---|---|---|---|
| P1 | `ReadLog` relê o arquivo desde o início a cada página, e `ExportLog` falha acima de ~8 MiB | O log ao vivo faria consultas repetidas a cada meio segundo, cada vez mais caras, e exportar um log grande não funciona | Novo `ReadLogFrom { id, offset, max_bytes }` que devolve `LogChunk { entries, next_offset, eof }`. Exportar passa a baixar em pedaços e a GUI grava no arquivo. O formato do arquivo de log é conferido na 3.0 |
| P2 | Versão exata no handshake; variante desconhecida derruba a conexão | GUI e daemon podem ficar em versões diferentes depois de uma atualização parcial | Aceitar faixa de versões (`min` e `max`) e responder `Unsupported` a requisição desconhecida, em vez de fechar |
| P3 | O servidor atende uma requisição por vez por conexão | Uma exportação lenta travaria os botões Parar e Executar | Documentar resposta em ordem e dar à GUI **duas conexões** (uma para comandos, outra para leitura de log), ou paralelizar com limite no servidor. Recomendo a segunda, que não mexe no servidor |
| P6 | `usize` no fio (`ReadLog`, `Stopped`); sem timeout de ociosidade | `usize` muda de tamanho entre 32 e 64 bits e vira contrato da GUI | Trocar por `u32` e `u64` já na mudança de P1 |

Como tudo isso muda `PROTOCOL_VERSION`, vai **junto, numa única subida** do número (de 1 para 2).

---

## Estrutura

```
crates/gui/                      novo crate (bin: win-scheduler-optimized-gui)
  Cargo.toml                     eframe, tokio, win-scheduler-optimized-core, win-scheduler-optimized-ipc, rfd; sem rusqlite
  build.rs                       cfg(windows): embute o manifesto requireAdministrator
  src/main.rs                    janela, runtime tokio, ligação UI <-> backend
  src/backend.rs                 thread do tokio: Client, reconexão, comandos e eventos
  src/state.rs                   estado da aplicação e reducers (puro, sem egui)
  src/form.rs                    modelo e validação do formulário de tarefa e de agenda (puro)
  src/fmt.rs                     duração, data local, rótulo e cor de status (puro)
  src/i18n.rs                    tabela central de textos (pt-BR)
  src/views/dashboard.rs         painel de tarefas
  src/views/task_editor.rs       criar e editar tarefa e agenda
  src/views/history.rs           histórico com filtros e paginação
  src/views/log_view.rs          detalhe da execução e log ao vivo
  src/views/settings.rs          configurações
  src/views/status_bar.rs        conexão, versão e uptime do daemon
```

Mudanças em outros crates:

- `ipc`: `ReadLogFrom`, faixa de versões, tipos de largura fixa (leva 3.0).
- `core` (ou `ipc`): função da pasta de dados compartilhada (D20).
- `service/src/main.rs`: passa a usar a função compartilhada.
- `.github/workflows/ci.yml`: compilar e testar o crate da GUI nas duas plataformas.

## Telas

1. **Painel.** Tabela com nome, resumo da agenda, próxima execução, último resultado e indicador de "rodando".
   Ações por linha: executar agora, parar, pausar ou retomar a agenda, editar, duplicar, excluir (com confirmação).
   Busca por nome. Dados de `Overview`, atualizados por eventos.
2. **Editor de tarefa.** Nome, descrição, script (seletor de arquivo; o tipo sai da extensão), argumentos, interpretador,
   pasta de trabalho, timeout, "permitir execuções simultâneas" e "guardar logs". Editor de agenda para as quatro formas
   (intervalo, diário, semanal, cron) com validação em tempo real e as **cinco próximas execuções** na tela.
3. **Histórico.** Filtros por tarefa, status e período; paginação por `limit` e `offset`; "limpar histórico da tarefa".
4. **Execução e log.** Cabeçalho (status, código de saída, duração, motivo da falha) e o log, com cores por saída
   (stdout e stderr), filtro por stream, rolagem automática, copiar e exportar para arquivo. Acompanha uma execução em
   andamento por `ReadLogFrom`.
5. **Configurações.** Todos os campos de `Settings`, com validação (`max_concurrent_executions >= 1`). O limite de
   concorrência vale na hora, sem reiniciar o daemon.
6. **Barra de status.** Estado da conexão ("conectado", "daemon parado", "reconectando"), versão e uptime do daemon.

## Tarefas

| # | Tarefa | Quem | Tam. | Depende de |
|---|---|---|---|---|
| 3.0 | Protocolo v2: `ReadLogFrom`, faixa de versões, `Unsupported`, `u32` e `u64` no fio (P1, P2, P6), testes de integração e migração da CLI (`logs`) para o novo pedido | Sonnet | L | |
| 3.1 | **Spike no Windows:** crate `gui` mínimo que abre uma janela com `glow` e depois com `wgpu`, em máquina sem GPU e por RDP. Confirma o MSRV da versão do eframe. Saída: backend escolhido e registrado em D14 | Sonnet (código), usuário (rodar no Windows) | M | |
| 3.2 | Esqueleto do crate `gui`, `i18n.rs`, `fmt.rs`, função da pasta de dados compartilhada (D20) e manifesto de elevação (`build.rs`) | Haiku, com especificação | M | 3.1 |
| 3.3 | `backend.rs`: thread do tokio, `Client`, `Subscribe`, reconexão com recuo, `Resync`, duas conexões (P3), canais de comando e de evento | Sonnet | L | 3.0, 3.2 |
| 3.4 | `state.rs`: estado e reducers para tarefas, execuções, conexão e erros, com testes sem janela | Sonnet | M | 3.3 |
| 3.5 | Painel e barra de status | Haiku, com a API do estado pronta | M | 3.4 |
| 3.6 | `form.rs` (validação e conversão para `Task` e `Schedule`) e editor de tarefa, com prévia das próximas execuções | Sonnet (formulário e agenda), Haiku (widgets) | L | 3.4 |
| 3.7 | Histórico com filtros e paginação | Haiku, com especificação | M | 3.4 |
| 3.8 | Detalhe da execução e visualizador de log ao vivo (`ReadLogFrom`, rolagem, filtro, exportar) | Sonnet | L | 3.3, 3.4 |
| 3.9 | Configurações | Haiku, com especificação | S | 3.4 |
| 3.10 | Testes de interface com `egui_kittest` (**confirmar que existe para a versão escolhida**): painel, editor com erro de validação, fluxo de executar e ver o log | Sonnet | M | 3.5 a 3.9 |
| 3.11 | CI: compilar e testar o `gui` em ubuntu e windows; no Windows, conferir que o `.exe` embute o manifesto de administrador | Haiku, com especificação | S | 3.2 |
| 3.12 | README: como abrir a GUI, elevação, capturas de tela e o checklist manual abaixo | Haiku | S | 3.9 |
| 3.13 | Revisão final com `rust-reviewer` e `security-reviewer` sobre o diff inteiro | Sonnet | S | todas |

### Paralelização

A 3.0 e a 3.1 são independentes (`ipc` e `gui`), então rodam em paralelo. A 3.2 espera a 3.1. Depois da 3.4, as telas
3.5, 3.7 e 3.9 (Haiku) rodam em paralelo com a 3.6 e a 3.8 (Sonnet): cada uma mexe num arquivo de `views/`. Nunca dois
executores no mesmo arquivo. A 3.4 define a API que as telas consomem, então o estado fecha antes das telas começarem.

---

## Aceite da leva 3

**Automático**
- Linux: testes do estado, do formulário e da formatação (sem janela), testes de integração do protocolo v2 e testes
  de interface com `egui_kittest`, com `clippy -D warnings` e `fmt` limpos.
- CI em ubuntu e windows: o crate `gui` compila e testa. No Windows o job confere o manifesto no `.exe`.
- O crate `gui` **não** puxa `rusqlite` no código de produção (conferir com
  `cargo tree -p win-scheduler-optimized-gui -e normal,build`; sem o `-e`, o `cargo tree` também lista as dependências de
  teste, e os testes do backend usam o `service` e o `storage` de propósito).

**Manual no Windows (só você consegue confirmar)**
1. Abrir `win-scheduler-optimized-gui.exe` por duplo clique: o UAC aparece e, depois de aceitar, a janela abre.
2. A janela também abre numa sessão RDP e numa VM sem GPU (valida a decisão D14).
3. Com o serviço parado, a barra mostra "daemon parado"; ao iniciar o serviço, a GUI reconecta sozinha e a lista aparece.
4. Criar uma tarefa `.bat` com caminho com espaços e agenda de 1 minuto: aparece no painel, dispara sozinha, e o log
   mostra os acentos corretamente.
5. Executar agora e acompanhar o log ao vivo: as linhas chegam enquanto o script roda, sem travar a janela.
6. Parar uma execução longa pela GUI: o status vira `interrupted`.
7. Abrir a GUI duas vezes: as duas recebem os eventos de uma execução disparada por uma delas.
8. Reiniciar o serviço com a GUI aberta: ela recupera a conexão e refaz a lista (`Resync`).
9. Exportar o log de uma execução grande (mais de 8 MiB) para arquivo, completo.
10. Mudar o limite de concorrência em Configurações e confirmar que vale sem reiniciar.
11. DPI alto (150% e 200%) e tela secundária: texto legível, nada cortado.

---

## Riscos

| Risco | Mitigação |
|---|---|
| Nada da GUI roda no Linux como no Windows; o backend gráfico pode não abrir em RDP ou VM sem GPU | Spike 3.1 antes de investir nas telas; lógica pura testada no Linux; aceite manual 2 |
| Elevação por manifesto: o usuário não administrador vê o UAC pedir credenciais | É o efeito esperado de D6. A GUI não tenta contornar o pipe |
| UI travar esperando o daemon | D16: nenhuma chamada IPC na thread da UI; testes de que a UI continua respondendo com o daemon parado |
| Log ao vivo caro ou com perda de linhas | `ReadLogFrom` com deslocamento em bytes (3.0) e teste com script que imprime muito |
| GUI e daemon em versões diferentes | Faixa de versões e `Unsupported` (3.0); a barra de status mostra a versão do daemon |
| Formulário de agenda aceitar o que o daemon recusa | `form.rs` reusa `Schedule::validate` e `Task::validate` do `core`, as mesmas regras do daemon |
| Mudança de protocolo quebrar a CLI | A 3.0 migra a CLI no mesmo trabalho e os testes de integração cobrem os dois clientes |
| Versão do eframe pedir Rust mais novo que o mínimo do projeto | Confirmar o MSRV na 3.1; se for preciso, subir `rust-version` do workspace de forma consciente e registrada |

## Pontos a decidir (nenhum bloqueia o início)

| # | Ponto | Observação |
|---|---|---|
| R1 | Botão "iniciar serviço" na barra quando o daemon está parado | A GUI já roda elevada, então poderia chamar `win-scheduler-optimized-winsvc`. Fica fora da v1 para não ampliar o código de Windows a validar |
| R2 | `Task::duplicate` grava `"(cópia)"` fixo no `core` | Com a tabela de textos da GUI, o certo seria a GUI nomear a cópia. Hoje funciona em pt-BR; decidir ao acrescentar um segundo idioma |
| R3 | Nomes de tarefa repetidos | O painel trabalha por id, mas a CLI escolhe o primeiro por nome. Decidir se o nome deve ser único (não verifiquei se o banco impede) |
| R4 | Q1 a Q6 da leva 2 | Continuam pendentes; Q5 (testes de transporte com o serviço instalado) atrapalha quem desenvolve a GUI no Windows |

## Estado

### 3.0 Protocolo v2: pronta no Linux

Verificado: 118 testes passando (10 novos: 3 no `core`, 1 no `ipc`, 6 de integração), `clippy -D warnings` no Linux e no
alvo Windows, `fmt` limpo, seis rodadas dos testes de integração sem falha e um teste de ponta a ponta com o binário
real (`run` acompanhando ao vivo e `logs` de um log de 3 MB). **Não verificado no Windows**, como todo o transporte
por pipe.

O que mudou em relação ao desenho acima:

- **Versões:** o cliente manda a mais nova que fala e o daemon responde com a **menor das duas**; só recusa um cliente
  mais velho que `MIN_PROTOCOL_VERSION` (1). Um daemon v1 continua recusando um cliente v2 (ele exige versão exata e
  não dá para mudá-lo): a GUI precisa de um daemon atualizado junto. O cliente expõe `protocol_version()` e
  `read_log_from` devolve `Unsupported` contra um daemon v1.
- **Tipos desconhecidos:** `#[serde(other)]` não serve para estes enums (rejeita a variante que ainda traz `params`
  ou `data`), então `Request`, `Response` e `Event` usam um desserializador tolerante (`or_unknown`) e
  `ErrorCode` usa `other`. Efeito colateral: uma requisição conhecida com parâmetros malformados também vira
  `Unknown` e recebe `Unsupported`, não um `Fatal` de "frame malformado".
- **P1:** `ReadLogFrom` devolve `LogChunk` (entradas, `next_offset`, `eof`), lê só linhas completas e deixa uma linha
  ainda sendo escrita para a próxima leitura. `Client::export_log` agora busca página por página (1 MiB) e não falha
  mais acima de 8 MiB; o pedido antigo `ExportLog` continua no daemon para clientes v1 e ainda dá `TooLarge`.
  `export_log` monta o texto inteiro em memória.
- **P3:** ficou a opção documentada. O daemon responde **em ordem** por conexão (comentário em `protocol.rs`) e a GUI
  usa duas conexões (3.3); nada mudou no servidor.
- **P6:** `usize` virou `u32` e `u64` no fio. **O timeout de ociosidade não foi feito** de propósito: uma GUI
  inscrita nos eventos fica ociosa por horas de forma legítima, e o pipe só aceita administradores.
- **P7 (já conhecida):** o caminho do socket Unix acima de ~108 bytes atrapalhou o teste de ponta a ponta no
  scratchpad. Continua pendente e só afeta desenvolvimento no Linux com `WIN_SCHEDULER_OPTIMIZED_DATA_DIR` longo.
- Pequeno: `print!` da CLI entra em pânico com `Broken pipe` quando a saída é cortada (`win-scheduler-optimized logs ... | head`).
  Já existia; não mexi.

### 3.1 Spike do backend gráfico: concluída, decisão `wgpu`

O spike (um binário `graphics-spike` que abria uma janela com o renderer pedido e mostrava o adaptador obtido) foi
rodado numa máquina Windows sem GPU. No Linux, com GPU, os dois renderers tinham aberto, o que não respondia à dúvida.
Resultado no Windows:

| Renderer | Resultado |
|---|---|
| `wgpu` | abriu; adaptador "Microsoft Basic Render Driver", backend `Dx12`, tipo `Cpu` (software) |
| `glow` | falhou: `OpenGL(PainterError("egui_glow requires opengl 2.0+. "))` |

Pelo critério do plano (`wgpu` abre e `glow` falha), a decisão é `wgpu`. Feito em seguida: a feature `glow` saiu do
`eframe` no `Cargo.toml` e o binário do spike foi removido (o código continua no histórico do git, commit `baac187`).
Não confirmei se a janela do spike foi vista desenhando; só que o adaptador foi obtido e o relatório impresso.

### 3.2 Esqueleto e 3.3 Backend: prontas no Linux

Feitas **antes** do resultado do spike, com `wgpu` provisório (a escolha é só uma feature do Cargo e não muda a
lógica). Verificado: fmt limpo, `clippy -D warnings` no Linux e no alvo Windows, testes verdes (11 do `gui` em
módulos puros, 11 de integração do backend contra um daemon real, 5 novos no `core`), oito rodadas seguidas dos
testes do backend sem falha. **Não verificado:** a janela em si (nunca abri o `win-scheduler-optimized-gui` com tela), o
manifesto de elevação (nenhum build MSVC rodou) e tudo no Windows.

O que existe:

- **D20:** `core::paths::data_dir(explicit)` resolve a pasta de dados (argumento, depois `WIN_SCHEDULER_OPTIMIZED_DATA_DIR`,
  depois o padrão da plataforma). O serviço usa a mesma função; a GUI também.
- **Crate `gui` virou lib + binário.** `win-scheduler-optimized-gui` é a aplicação (na época, esqueleto: barra de status e
  lista de tarefas); o `graphics-spike` da 3.1 existiu aqui e foi removido depois da decisão da D14. O
  manifesto `requireAdministrator` (`build.rs`, só para o `win-scheduler-optimized-gui`, só MSVC) usa
  `/MANIFEST:EMBED` e `/MANIFESTUAC`; **a sintaxe das aspas desse argumento é de memória** e a 3.11 (conferir o
  `.exe` no CI do Windows) é quem confirma. No alvo GNU, usado só para checar tipos daqui, avisa e não embute.
- **`i18n.rs`:** enum `Text` e um `match` por idioma; acrescentar inglês é uma função nova e o compilador aponta o
  que falta. **`fmt.rs`:** durações, data local (fuso por parâmetro, para testar), bytes, resumo de agenda, rótulo e
  "tom" de status, texto da barra de conexão.
- **`backend.rs`** (D16, D17, P3):
  - `Backend::spawn(endpoint, config, repaint)` cria a thread com o runtime; a UI usa `send`, `try_recv` e `drain`,
    que nunca esperam. Testado: 1000 comandos enviados sem daemon em menos de 1 s.
  - Entra em `Subscribe` antes da primeira consulta, então nada se perde. `TasksChanged` e `ExecutionChanged`
    refazem o `Overview` (juntando rajadas em uma consulta); `Resync` ou atraso do cliente refazem tudo e avisam
    a UI com `Update::Resynced`.
  - Sem daemon ou com a conexão perdida: `ConnectionState::Down { reason, retry_in }`, recuo de 1 s a 10 s (testado
    com tempos curtos), e os comandos falham na hora com `Failure::NotConnected`. Reconecta sozinho, inclusive
    depois de reiniciar o daemon (teste com os dados preservados).
  - **Duas conexões:** comandos e eventos numa, leitura de log (acompanhar e exportar) na outra, aberta no primeiro
    uso e trocada se quebrar. Teste: parar uma execução enquanto o log dela é acompanhado.
  - `FollowLog { id, offset }` acompanha o log por `ReadLogFrom` até a execução terminar, lendo o estado da
    execução **antes** do log (senão a última linha poderia se perder; o teste confere a linha `finished:`).
    `LogUpdate::Chunk` traz `next_offset` para retomar depois de uma reconexão.
  - `ExportLog { id, path }` grava o arquivo no backend; o texto inteiro passa pela memória (limite herdado do
    `Client::export_log`).
- **Decisões pequenas que tomei:** a thread do backend só termina quando a UI some (`Drop` fecha o canal); nenhuma
  tela guarda estado do daemon além do que o `Update` entrega; as mensagens de erro do daemon aparecem como vêm (em
  inglês), só as da própria GUI passam pela tabela de textos.
- **Ainda não feito:** `state.rs` (3.4) e as telas. O `main.rs` atual só prova a ligação e será substituído.

### 3.4 Estado: pronta no Linux

`crates/gui/src/state.rs`, sem egui. Verificado: fmt, `clippy -D warnings` no Linux e no alvo Windows, 24 testes
novos (35 no `gui`), suíte inteira verde, sem `rusqlite` na produção.

API que as telas consomem:

- **`AppState::apply(update, now) -> Vec<Command>`** aplica um `Update` do backend e devolve os comandos que o
  chamador deve enviar (o estado não envia nada sozinho, então os testes veem exatamente o que cada transição pede).
  O `main.rs` já faz esse laço (`pump`).
- **`AppState::go(screen) -> Vec<Command>`** troca de tela com os efeitos certos: abrir o histórico consulta; abrir uma
  execução carrega o cabeçalho e segue o log; sair de uma execução manda `StopFollowing`. Telas: `Dashboard`,
  `TaskEditor { task: Option<TaskId> }`, `History`, `Execution(id)`, `Settings`.
- **Painel:** `tasks` (substituída inteira a cada `Overview`, nunca mesclada), `tasks_loaded`, `search` e
  `visible_tasks()` (busca por nome sem diferenciar maiúsculas), `running_count()`, `task(id)`, conexão e
  `DaemonStatus::uptime_secs(now)` (continua contando entre relatórios).
- **Histórico (`HistoryState`):** filtro (tarefa, status, período), página de 50 com uma linha a mais pedida para saber
  se há próxima, `request`, `set_filter` (volta à página 0), `next_page`, `previous_page`. Resposta de consulta
  antiga é ignorada (etiqueta `tag`); página que esvaziou volta uma; `ExecutionChanged` atualiza, remove ou insere
  linhas sem nova consulta, só enquanto a tela está aberta.
- **Log (`LogView`):** acumula `LogChunk`s da execução aberta (de outra execução, descarta), guarda `next_offset`,
  filtro por stream, `visible()` e `visible_text()` (para copiar), teto de 200 000 linhas em memória
  (`dropped` conta o que saiu da tela), `is_live()`, `missing`, `failure` com `retry_log()`.
- **Avisos (`Notice`):** resultados (`Started`, `Stopped`, `TaskSaved`, `Exported`, `Done`, `Error`) numerados;
  `notices_since(id)` deixa várias telas reagirem ao mesmo aviso (o editor fecha em `TaskSaved`). Falhas que têm
  lugar na própria tela (`QueryHistory`, `GetExecution`, `FollowLog`) aparecem lá, não como aviso.

Decisões:

- **Reconexão refaz o que está aberto e retoma o log do `next_offset`;** `Resynced` refaz histórico e cabeçalho mas
  **não** reinicia o acompanhamento do log (ele lê o arquivo, não depende de eventos). Um chunk repetido (dois
  acompanhamentos sobrepostos na reconexão) é ignorado pelo `next_offset`, então nenhuma linha aparece duas vezes.
- `Command` ganhou `PartialEq` (para os testes compararem o que o estado pede).
- O formulário de tarefa (`form.rs`) **não** está aqui: é a 3.6, e o rascunho da edição fica nele, não no estado.

### 3.5 a 3.9 Telas: prontas no Linux

Escritas por cinco agentes Haiku em paralelo (no máximo três por vez), cada um numa worktree própria e dono de um
arquivo `views/<tela>.rs` e de um `i18n/<tela>.rs`; eu montei antes o terreno compartilhado e revisei e integrei
cada entrega. Verificado: fmt, `clippy -D warnings` no Linux e no alvo Windows, 180 testes do `gui`, 11 de
integração do backend, suíte inteira verde. **Não verificado:** nenhuma tela foi vista numa janela de verdade
(os testes desenham em memória, sem clicar nem digitar), nenhum seletor de arquivo foi aberto, nada rodou no Windows.

- **Contrato das telas** (`views/mod.rs`): `show(&mut self, ui, &mut AppState) -> Outcome`. A tela só desenha e
  devolve o que o usuário pediu (`Outcome { commands, navigate }`); a casca (`app.rs`) é quem envia ao backend e
  navega. Textos: um arquivo por tela em `i18n/`, mais a tabela comum em `i18n/mod.rs`.
- **Casca (`app.rs`):** navegação por abas (Tarefas, Histórico, Configurações), barra de status, e o laço
  `pump` que leva as atualizações do backend ao estado. `main.rs` só abre a janela.
- **3.5 Painel:** tabela com agenda, próxima execução, último resultado e ações por linha; exclusão com confirmação;
  ações desabilitadas sem conexão. **3.7 Histórico:** filtros (tarefa, status, período), páginas de 50, limpar
  histórico da tarefa; o atalho de período só recalcula o `since` quando o usuário o troca (senão o filtro mudaria
  sozinho a cada quadro). **3.9 Configurações:** rascunho com validação em pt-BR, tamanhos em MiB sem perda de ida e
  volta, e o rascunho acompanha o serviço campo a campo sem apagar o que o usuário digitou.
- **3.6 Editor:** `form.rs` (meu, 17 testes) faz modelo, validação e prévia das cinco próximas execuções no fuso
  local, usando `Task::validate` e `Schedule::validate` do `core`; um intervalo que não muda de tamanho mantém a
  âncora. A tela liga widgets a ele, fecha ao receber `TaskSaved` e mostra o erro do daemon se o salvar falhar. Os
  seletores de arquivo (`rfd`) rodam numa thread própria. **3.8 Log:** lista virtualizada (`show_rows`) com cache
  dos índices visíveis, filtro por saída, copiar, exportar para arquivo, cronômetro da execução em andamento.

Pontos que ficaram para decidir ou medir:

- **Salvar desabilitado em formulário novo.** Com nome e script em branco o botão fica cinza e só aparece a dica
  "corrija para salvar", sem campo vermelho (os obrigatórios só ficam vermelhos depois de editados). Alternativa:
  deixar Salvar clicável e revelar os erros ao clicar (uma linha em `editor.rs::actions`).
- **"Parar" cancela todas as execuções da tarefa**, não só a aberta (o comando do backend é por tarefa). Decidir se
  o botão deve avisar.
- **Log de 200 mil linhas:** só foi testado o desenho com 5 000; falta medir o tempo de quadro.
- **Erro do daemon na validação final** aparece como "valor fora do permitido" sob o campo Nome (é o que o
  `form.rs` devolve para uma recusa que as checagens locais não previram).
- **Estado das telas na memória do egui:** o painel, o histórico e as configurações guardam o estado local na
  memória temporária do egui (ids fixos), porque foram escritas antes de eu permitir campos. Funciona e está
  testado; migrar para campos da struct é opcional.
- **Seletor de arquivo no Linux** pode exigir a thread principal em alguns backends; o alvo é o Windows, onde o
  diálogo Win32 deve funcionar numa thread, mas isso não foi verificado.

### Executar na sessão do usuário (`RunAs::UserSession`): código pronto, falta rodar no Windows

Nasceu de um teste real: um robô com `headless=False` rodava pelo WinSchedulerOptimized, o log mostrava a execução, e nenhum
navegador aparecia. O serviço é LocalSystem na **sessão 0**, que desde o Vista não tem área de trabalho: o navegador
abre numa tela invisível, e o script ainda vê o perfil do SYSTEM (sem OneDrive, sem unidades mapeadas, sem logins
salvos do usuário). Já constava como limitação conhecida da Leva 2.

- **Modelo:** `Task.run_as` (`Service`, o padrão, ou `UserSession`), com `serde(default)`: clientes e bancos antigos
  continuam valendo como `Service`. O banco ganhou a migração 2 (`ALTER TABLE tasks ADD COLUMN run_as TEXT NOT NULL
  DEFAULT 'service'`), testada contra uma base de versão 1. O protocolo **não** subiu de versão (campo opcional);
  uma GUI nova falando com um daemon antigo gravaria a tarefa sem o campo, em silêncio.
- **Executor** (`core/executor/interactive.rs`, só Windows): acha a sessão do usuário (console, ou uma sessão RDP
  ativa), pega o token (`WTSQueryUserToken`), troca o token elevado de um administrador pelo **limitado** (o que um
  duplo clique daria: unidades de rede mapeadas e o comportamento esperado de navegadores), lê o ambiente do usuário,
  resolve o programa no `PATH` **dele** (o serviço procuraria no `PATH` do sistema), monta a linha de comando (`.bat`
  e `.cmd` por `cmd /d /s /c`, recusando argumentos com `"`, `%` ou quebra de linha), cria os canos de saída com uma
  **lista explícita de handles herdados** (stdin em `NUL`, os dois canos), inicia suspenso em `winsta0\default`, põe
  num Job Object (o "Parar" mata a árvore) e retoma. Sem ninguém logado, a execução **falha** com um motivo claro
  em vez de rodar escondida.
- **Parte pura testada no Linux** (`executor/winlaunch.rs`, 12 testes): aspas no formato do `CreateProcess`, linha de
  comando de `.bat`, leitura e montagem do bloco de ambiente, busca do programa no `PATH` com `PATHEXT`.
- **Motor e CLI:** `executor::spawn_as(task.run_as, ..)`; o log diz `started (in the user's session): ...`;
  `win-scheduler-optimized add ... --user-session`. **GUI:** caixa "Executar na sessão do usuário logado (janela visível)" no
  editor, com a explicação.
- **Verificado:** fmt, `clippy -D warnings` no Linux e no alvo Windows (o `unsafe` passa na checagem de tipos),
  58 testes do `core`, 14 do `storage`, 188 do `gui`. **Não verificado: nada disso foi executado no Windows.**
  Pontos em que eu apostaria que aparecem problemas: privilégios do `CreateProcessAsUserW` no serviço, a obtenção do
  token limitado, a lista de handles herdados, a leitura dos canos (feita por threads de bloqueio do tokio) e o
  `PATH`/`ComSpec` do usuário.
- **Limites conhecidos:** exige usuário logado (sessão ativa; tela bloqueada conta como ativa, e o navegador abre
  atrás da tela de bloqueio); com vários usuários, vale o do console; um processo-neto que segura o cano de saída
  (um navegador deixado aberto) mantém uma thread de leitura presa até ele fechar; não há seletor de usuário nem
  credencial própria (a tarefa roda como quem estiver logado).

**Como testar no Windows** (o serviço precisa ser reinstalado para pegar o executável novo):

```powershell
# PowerShell como Administrador, na pasta do projeto
git pull
cargo build --workspace
.\target\debug\win-scheduler-optimized.exe service stop
.\target\debug\win-scheduler-optimized.exe service uninstall
.\target\debug\win-scheduler-optimized.exe service install
.\target\debug\win-scheduler-optimized.exe service start
```

Depois, no PowerShell **sem** elevação, com você logado, uma tarefa de teste que só abre o bloco de notas:

```powershell
.\target\debug\win-scheduler-optimized.exe add "Bloco" "C:\Windows\System32\notepad.exe" --user-session
.\target\debug\win-scheduler-optimized.exe run Bloco
```

O Bloco de Notas deve aparecer na sua tela. Em seguida, o robô real, marcando a caixa no editor da GUI.

### 3.10 a 3.13 Testes de interface, CI, README e revisão: 3.10 a 3.12 prontas no Linux, 3.13 só em parte, passo do CI do Windows por confirmar

Verificado: fmt, `clippy -D warnings` no Linux e no alvo Windows, `cargo test --workspace` inteiro verde (192 testes
unitários do `gui`, 11 do backend, **13 de interface novos**), seis rodadas seguidas dos de interface sem falha,
`cargo tree -p win-scheduler-optimized-gui -e normal,build` sem `rusqlite` e um único `egui` 0.37 na árvore. **Não verificado:**
o passo do CI que confere o manifesto (PowerShell, nunca rodou: não há `pwsh` aqui) e nada da janela no Windows.

- **3.10:** `crates/gui/tests/ui.rs`, com `egui_kittest` 0.37.0 sem features (sem `wgpu` nem `snapshot`: o CI não tem
  GPU). Cada tela roda num `Harness` que guarda a tela, o `AppState` e o que ela pediu (`Outcome`); o teste acha o
  botão pelo rótulo (vindo do `i18n`, não de texto fixo), clica e lê o comando ou a navegação resultante. Cobre o
  painel (executar agora numa de duas linhas, parar, botões desligados sem conexão, excluir só com confirmação,
  cancelar), o editor (formulário vazio não salva, tipo de script desconhecido mostra o erro, formulário certo salva
  e o `TaskSaved` do daemon fecha a tela, sem conexão não salva, cancelar com alterações pergunta) e a execução
  (abrir pede cabeçalho e log, linhas chegam e se acumulam, o filtro de erros esconde e devolve, parar e voltar).
  Nunca clica nos botões de arquivo (`rfd` abriria um diálogo de verdade).
- **Bug real achado e corrigido: "Excluir" no painel não fazia nada.** `pending_key` usava `ui.scope_id()`, e no
  egui 0.37 um `Ui` filho tem escopo próprio (`pai.with("child")`). `table()` roda dentro de `ui::page` (um filho) e
  gravava o pedido de exclusão numa chave; `delete_dialog()` lia com o `Ui` da tela, outra chave: o diálogo nunca
  abria. O teste unitário antigo gravava a chave pelo `Ui` externo e por isso passava. Agora a chave é fixa
  (`Id::unique`). As outras telas já usavam ids fixos. Veio de um teste de interface que falhava antes da correção.
- **Achado que ficou para decidir: os campos de texto do editor não têm nome acessível.** O rótulo ao lado é um
  `label` solto, sem `labelled_by`, então leitor de tela e o verificador do kittest (9 campos acusados) não
  sabem o que cada campo é. O teste do editor desliga essa checagem (`check_names = false`, comentado) e acha os
  campos pela ordem (0 = nome, 1 = caminho do script). Corrigir é fazer `ui::field` entregar o id do rótulo ao
  campo e encadear `.labelled_by(id)` nos ~9 campos do editor e nos das configurações; aí os testes poderiam achar
  os campos pelo nome e a checagem voltaria a ligar. O painel e a execução passam na checagem.
- **Telas com spinner (execução em andamento, "Salvando…") nunca "assentam"**, então `Harness::run` estoura o limite
  de passos; esses testes usam `run_steps(3)`.
- **3.11:** o `test` do CI já compilava e testava a GUI em ubuntu e windows (verde nos últimos cinco commits). Entraram
  dois passos: `cargo tree` sem `rusqlite` (nas duas) e, no Windows, uma busca de bytes por `requireAdministrator`
  que exige o texto em `win-scheduler-optimized-gui.exe` e **proíbe** em `win-scheduler-optimized.exe` e nos executáveis de teste
  (`ui-*`, `backend-*`, `win_scheduler_optimized_gui-*`): o runner é elevado e não perceberia um executável de teste que exigisse
  elevação (erro 740 para quem não está elevado). **Resultado do primeiro CI (04/12/2026):** a sintaxe do
  `/MANIFESTUAC` em `build.rs` está certa, `win-scheduler-optimized-gui.exe` embute `requireAdministrator` (D15 confirmada em
  build MSVC) e a CLI e o `backend-*.exe` não. A checagem pegou um erro real: o executável de teste do `[[bin]]`
  (`win_scheduler_optimized_gui-*.exe`, vazio, o `main.rs` não tem testes) também recebia o manifesto, e pediria elevação no
  `cargo test` de quem não está elevado. Corrigido com `test = false` no `[[bin]]` do `Cargo.toml`.
- **3.12:** README com a seção *Usar a GUI* (como abrir, por que o UAC aparece, telas, wgpu sem GPU), o checklist
  manual de 13 itens (os 11 do plano, mais a conferência do "Excluir" e dos diálogos de arquivo) e o estado atual
  atualizado. **Capturas de tela não foram incluídas**: a GUI nunca foi vista numa tela real a partir daqui; ficam
  para quem rodar no Windows.
- **3.13: só em parte, e não é a revisão que o plano descreve.** Feita por mim, sem os agentes `rust-reviewer` e
  `security-reviewer` (não foram pedidos). Olhei `ipc/src/pipe_security.rs` (DACL protegida só SYSTEM e
  Administradores, `bInheritHandle: 0`, `LocalFree` no `Drop`) e a criação do pipe em `transport.rs`
  (`first_pipe_instance(true)` e `reject_remote_clients(true)`): sem achados. **Mas esse é código da leva 2, não o diff
  da leva 3.** O crate `gui` (cerca de 10 mil linhas) e o protocolo v2 não passaram por revisão linha a linha; o
  `unsafe` de `core/src/executor/interactive.rs` já foi revisto no commit `ec13931` e não foi relido. Falta rodar
  `/rust-review` e o `security-reviewer` sobre `baac187..HEAD`, o que depende de o usuário autorizar os agentes.

## Fora desta leva

Ícone de bandeja e notificações, instalador MSI, escolher o usuário ou guardar credencial para "executar como", tema escuro e atalhos extras, importar e
exportar tarefas, tradução para inglês (a estrutura fica pronta), benchmarks (fase 4) e Event Log.
