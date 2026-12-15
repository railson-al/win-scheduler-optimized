WinSchedulerOptimized - Guia de instalacao (Windows)
====================================================

Este zip instala por linha de comando. O caminho mais simples e o instalador
WinSchedulerOptimized-<versao>-x64-setup.exe, na mesma pagina de Releases.

REQUISITOS
- Windows 10/11 ou Windows Server 2016+
- Sistema 64 bits (x64)
- Conta de administrador
- Nao precisa de Rust nem de outras ferramentas de desenvolvimento

INSTALAR
1. Descompacte o arquivo WinSchedulerOptimized-<versao>-x64.zip em uma pasta.
2. Se o zip foi baixado da internet, desbloqueie os arquivos. No PowerShell,
   dentro da pasta descompactada, execute:
       Get-ChildItem | Unblock-File
3. Abra o PowerShell como administrador, entre na pasta descompactada e execute:
       powershell -ExecutionPolicy Bypass -File .\install.ps1
   Para escolher outra pasta de dados:
       powershell -ExecutionPolicy Bypass -File .\install.ps1 -DataDir D:\WinSchedulerOptimized

O instalador registra o servico "WinSchedulerOptimized" (inicio automatico, conta
LocalSystem), inicia o servico e cria um atalho no Menu Iniciar.

ONDE FICAM AS COISAS
- Programas: C:\Program Files\WinSchedulerOptimized
  (win-scheduler-optimized.exe = servico e CLI; win-scheduler-optimized-gui.exe = interface grafica)
- Dados: C:\ProgramData\WinSchedulerOptimized (ou a pasta informada em -DataDir)
- Logs: <pasta de dados>\logs
- Arquivos do servico: <pasta de dados>\service

USAR
- Interface grafica: Menu Iniciar > WinSchedulerOptimized (pede elevacao do Windows).
- Linha de comando: abra um terminal como administrador e execute, por exemplo:
      & "C:\Program Files\WinSchedulerOptimized\win-scheduler-optimized.exe" list
- Status do servico:
      & "C:\Program Files\WinSchedulerOptimized\win-scheduler-optimized.exe" service status

ATUALIZAR
Baixe o pacote mais novo, descompacte e execute novamente o install.ps1 dele
(como administrador), com a interface grafica fechada. Os dados e a pasta de
dados em uso sao mantidos.

VINDO DO SCRIPTRUNNER (NOME ANTIGO)
Execute o install.ps1 normalmente. Ele remove o servico, os programas e o
atalho antigos e leva as tarefas e o historico para a instalacao nova. Feche a
interface grafica antiga antes. Scripts seus que chamam scriptrunner.exe
precisam passar a chamar win-scheduler-optimized.exe.

DESINSTALAR
Dentro da pasta do pacote, como administrador:
    powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
Isso para e remove o servico, o atalho e os programas em Program Files, e
mantem os dados. Para apagar tambem os dados, use -PurgeData (pede a
confirmacao digitando SIM; use -Force para nao perguntar):
    powershell -ExecutionPolicy Bypass -File .\uninstall.ps1 -PurgeData

OBSERVACAO
Tarefas que rodam "na sessao do usuario" so mostram janela quando ha um
usuario logado (por exemplo, uma sessao RDP ativa). Sem sessao ativa, elas
rodam sem interface.
