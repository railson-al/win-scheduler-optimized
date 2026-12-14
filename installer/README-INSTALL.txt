ScriptRunner - Guia de instalacao (Windows)
===========================================

REQUISITOS
- Windows 10/11 ou Windows Server 2016+
- Sistema 64 bits (x64)
- Conta de administrador
- Nao precisa de Rust nem de outras ferramentas de desenvolvimento

INSTALAR
1. Descompacte o arquivo ScriptRunner-<versao>-x64.zip em uma pasta.
2. Se o zip foi baixado da internet, desbloqueie os arquivos. No PowerShell,
   dentro da pasta descompactada, execute:
       Get-ChildItem | Unblock-File
3. Abra o PowerShell como administrador, entre na pasta descompactada e execute:
       powershell -ExecutionPolicy Bypass -File .\install.ps1
   Para escolher outra pasta de dados:
       powershell -ExecutionPolicy Bypass -File .\install.ps1 -DataDir D:\ScriptRunner

O instalador registra o servico "ScriptRunner" (inicio automatico, conta
LocalSystem), inicia o servico e cria um atalho no Menu Iniciar.

ONDE FICAM AS COISAS
- Programas: C:\Program Files\ScriptRunner
  (scriptrunner.exe = servico e CLI; scriptrunner-gui.exe = interface grafica)
- Dados: C:\ProgramData\ScriptRunner (ou a pasta informada em -DataDir)
- Logs: <pasta de dados>\logs
- Arquivos do servico: <pasta de dados>\service

USAR
- Interface grafica: Menu Iniciar > ScriptRunner (pede elevacao do Windows).
- Linha de comando: abra um terminal como administrador e execute, por exemplo:
      & "C:\Program Files\ScriptRunner\scriptrunner.exe" list
- Status do servico:
      & "C:\Program Files\ScriptRunner\scriptrunner.exe" service status

ATUALIZAR
Baixe o pacote mais novo, descompacte e execute novamente o install.ps1 dele
(como administrador). Os dados sao mantidos.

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
