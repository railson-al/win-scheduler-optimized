<#
.SYNOPSIS
    Instala o ScriptRunner como servico do Windows.
.DESCRIPTION
    Remove a instalacao anterior (os dados sao mantidos), registra o servico,
    copia os binarios para Program Files, inicia o servico e cria o atalho no
    Menu Iniciar. Deve ser executado como administrador.
.PARAMETER DataDir
    Pasta de dados do ScriptRunner. Padrao: $env:ProgramData\ScriptRunner.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1 -DataDir D:\ScriptRunner
#>
#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$DataDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

function Test-Administrador {
    $identidade = [Security.Principal.WindowsIdentity]::GetCurrent()
    $principal = [Security.Principal.WindowsPrincipal]::new($identidade)
    return $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
}

if (-not (Test-Administrador)) {
    Write-Error -Message 'Execute como administrador.' -ErrorAction Continue
    exit 1
}

$installDir = Join-Path $env:ProgramFiles 'ScriptRunner'
$installedExe = Join-Path $installDir 'scriptrunner.exe'
$installedGui = Join-Path $installDir 'scriptrunner-gui.exe'
$shortcutPath = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\ScriptRunner.lnk'

try {
    $src = Join-Path $PSScriptRoot 'scriptrunner.exe'
    if (-not (Test-Path -LiteralPath $src)) {
        throw 'scriptrunner.exe nao encontrado ao lado deste script.'
    }
    $guiSrc = Join-Path $PSScriptRoot 'scriptrunner-gui.exe'
    if (-not (Test-Path -LiteralPath $guiSrc)) {
        Write-Warning 'scriptrunner-gui.exe nao encontrado ao lado deste script; a interface grafica nao sera instalada.'
    }

    Write-Host '[1/4] Removendo instalacao anterior (os dados sao mantidos)...'
    if (Test-Path -LiteralPath $installedExe) {
        & $installedExe service uninstall | Out-Null
    } else {
        & $src service uninstall | Out-Null
    }

    Write-Host '[2/4] Registrando o servico e copiando os arquivos...'
    $installArgs = @('service', 'install')
    if ($DataDir) {
        $installArgs += @('--data-dir', $DataDir)
    }
    & $src @installArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao instalar o servico (codigo $LASTEXITCODE)."
    }
    if (-not (Test-Path -LiteralPath $installedExe)) {
        throw "scriptrunner.exe nao foi copiado para $installDir."
    }

    Write-Host '[3/4] Iniciando o servico...'
    & $installedExe service start
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao iniciar o servico (codigo $LASTEXITCODE)."
    }

    Write-Host '[4/4] Criando atalho no Menu Iniciar...'
    if (Test-Path -LiteralPath $installedGui) {
        $shell = New-Object -ComObject WScript.Shell
        $atalho = $shell.CreateShortcut($shortcutPath)
        $atalho.TargetPath = $installedGui
        $atalho.WorkingDirectory = $installDir
        $atalho.Description = 'ScriptRunner - gerenciador de scripts'
        $atalho.Save()
    } else {
        Write-Warning 'scriptrunner-gui.exe nao instalado; atalho nao criado.'
    }

    $dadosDir = if ($DataDir) { $DataDir } else { Join-Path $env:ProgramData 'ScriptRunner' }

    Write-Host ''
    Write-Host 'Status do servico:'
    & $installedExe service status
    Write-Host ''
    Write-Host 'Instalacao concluida.'
    Write-Host "Binarios: $installDir"
    Write-Host "Dados: $dadosDir"
    Write-Host 'Interface grafica: Menu Iniciar > ScriptRunner (pede elevacao).'
    Write-Host "CLI (em um terminal elevado): & `"$installedExe`" list"
    Write-Host 'Para atualizar, execute install.ps1 de um pacote mais novo; os dados sao mantidos.'
    exit 0
} catch {
    Write-Host "[ERRO] $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
