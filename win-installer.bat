@echo off
rem ============================================================================
rem  WinSchedulerOptimized - instalador para Windows (quem tem Rust compila aqui).
rem
rem  Compila o release e instala o WinSchedulerOptimized: copia win-scheduler-optimized.exe e
rem  win-scheduler-optimized-gui.exe para %ProgramFiles%\WinSchedulerOptimized, instala e inicia o
rem  servico "WinSchedulerOptimized" e cria o atalho "WinSchedulerOptimized" no Menu Iniciar. Pode
rem  ser executado de novo a qualquer momento para atualizar: o servico antigo
rem  e removido e o novo instalado, e os dados (banco e logs) sao mantidos.
rem
rem  Requisitos: Rust (rustup) e Visual Studio Build Tools com a carga
rem  "Desktop development with C++". Execute como administrador.
rem
rem  Para servidores SEM Rust, o caminho recomendado e o pacote pronto
rem  (WinSchedulerOptimized-<versao>-x64.zip, das Releases do GitHub): descompacte e
rem  execute install.ps1 como administrador. Veja a secao "Instalar num servidor"
rem  do README.
rem
rem  Argumentos opcionais sao repassados ao install.ps1, por exemplo:
rem      win-installer.bat -DataDir D:\win-scheduler-optimized\dados
rem
rem  Defina NO_PAUSE=1 para nao esperar uma tecla no final (uso em automacao).
rem
rem  Este arquivo deve usar fim de linha CRLF (ver .gitattributes).
rem ============================================================================
setlocal EnableExtensions
cd /d "%~dp0"

call :run %*
set "RC=%errorlevel%"

echo.
if "%RC%"=="0" (
    echo === Concluido ===
) else (
    echo === Falhou, codigo %RC% ===
)
if not defined NO_PAUSE pause
exit /b %RC%

:run
set "RELEASE=%~dp0target\release"
set "PKG=%~dp0target\release\pkg"

echo.
echo === WinSchedulerOptimized: instalador ===

rem Administrador: instalar o servico e abrir o pipe exigem elevacao.
fltmc >nul 2>&1
if errorlevel 1 (
    echo.
    echo [ERRO] Execute este arquivo como administrador: botao direito e "Executar como administrador".
    exit /b 1
)

where cargo >nul 2>&1
if errorlevel 1 (
    echo.
    echo [ERRO] O cargo nao foi encontrado no PATH. Instale o Rust em https://rustup.rs
    echo        e abra um terminal novo. Tambem e preciso o Visual Studio Build Tools
    echo        com a carga "Desktop development with C++".
    exit /b 1
)

echo.
echo [1/2] Compilando o release. A primeira vez demora alguns minutos.
cargo build --release -p win-scheduler-optimized-service -p win-scheduler-optimized-gui
if errorlevel 1 (
    echo.
    echo [ERRO] A compilacao falhou. Veja a mensagem acima.
    exit /b 1
)

echo.
echo [2/2] Montando o pacote e instalando. Os dados sao mantidos.
rem Pasta de staging: install.ps1 instala os .exe que estao ao lado dele.
if exist "%PKG%" rmdir /s /q "%PKG%"
mkdir "%PKG%"
copy /y "%RELEASE%\win-scheduler-optimized.exe" "%PKG%\" >nul
if errorlevel 1 (
    echo.
    echo [ERRO] Nao foi possivel copiar win-scheduler-optimized.exe para o pacote.
    exit /b 1
)
copy /y "%RELEASE%\win-scheduler-optimized-gui.exe" "%PKG%\" >nul
if errorlevel 1 (
    echo.
    echo [ERRO] Nao foi possivel copiar win-scheduler-optimized-gui.exe para o pacote.
    exit /b 1
)
copy /y "%~dp0installer\install.ps1" "%PKG%\" >nul
if errorlevel 1 (
    echo.
    echo [ERRO] Nao foi possivel copiar installer\install.ps1 para o pacote.
    exit /b 1
)

powershell -NoProfile -ExecutionPolicy Bypass -File "%PKG%\install.ps1" %*
if errorlevel 1 (
    echo.
    echo [ERRO] A instalacao falhou. Veja a mensagem acima.
    exit /b 1
)

echo.
echo Pronto. O servico WinSchedulerOptimized esta rodando e sobe junto com o Windows.
echo.
echo   Interface grafica: Menu Iniciar ^> WinSchedulerOptimized, ou
echo     "%ProgramFiles%\WinSchedulerOptimized\win-scheduler-optimized-gui.exe"
echo     (pede elevacao ao abrir).
echo.
echo   Linha de comando ^(terminal como administrador^):
echo     "%ProgramFiles%\WinSchedulerOptimized\win-scheduler-optimized.exe" list
echo.
echo   Para atualizar depois de um "git pull", execute este arquivo de novo.
exit /b 0
