<#
.SYNOPSIS
    Instala o WinSchedulerOptimized como servico do Windows.
.DESCRIPTION
    Remove a instalacao anterior (os dados sao mantidos), registra o servico,
    copia os binarios para Program Files, inicia o servico e cria o atalho no
    Menu Iniciar. Deve ser executado como administrador.

    Se houver uma instalacao com o nome antigo do produto (ScriptRunner), ela e
    substituida: o servico antigo e removido e os dados passam para a nova.
.PARAMETER DataDir
    Pasta de dados do WinSchedulerOptimized. Padrao: a da instalacao existente, ou
    $env:ProgramData\WinSchedulerOptimized.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\install.ps1 -DataDir D:\WinSchedulerOptimized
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

$installDir = Join-Path $env:ProgramFiles 'WinSchedulerOptimized'
$installedExe = Join-Path $installDir 'win-scheduler-optimized.exe'
$installedGui = Join-Path $installDir 'win-scheduler-optimized-gui.exe'
$shortcutPath = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\WinSchedulerOptimized.lnk'

try {
    $src = Join-Path $PSScriptRoot 'win-scheduler-optimized.exe'
    if (-not (Test-Path -LiteralPath $src)) {
        throw 'win-scheduler-optimized.exe nao encontrado ao lado deste script.'
    }
    $guiSrc = Join-Path $PSScriptRoot 'win-scheduler-optimized-gui.exe'
    if (-not (Test-Path -LiteralPath $guiSrc)) {
        Write-Warning 'win-scheduler-optimized-gui.exe nao encontrado ao lado deste script; a interface grafica nao sera instalada.'
    }

    Write-Host '[1/2] Instalando e iniciando o servico (dados existentes sao mantidos)...'
    $setupArgs = @('service', 'setup')
    if ($DataDir) {
        $setupArgs += @('--data-dir', $DataDir)
    }
    & $src @setupArgs
    if ($LASTEXITCODE -ne 0) {
        throw "Falha ao instalar o servico (codigo $LASTEXITCODE)."
    }

    Write-Host '[2/2] Criando atalho no Menu Iniciar...'
    if (Test-Path -LiteralPath $installedGui) {
        $shell = New-Object -ComObject WScript.Shell
        $atalho = $shell.CreateShortcut($shortcutPath)
        $atalho.TargetPath = $installedGui
        $atalho.WorkingDirectory = $installDir
        $atalho.Description = 'WinSchedulerOptimized - gerenciador de scripts'
        $atalho.Save()
    } else {
        Write-Warning 'win-scheduler-optimized-gui.exe nao instalado; atalho nao criado.'
    }

    Write-Host ''
    Write-Host 'Instalacao concluida.'
    Write-Host "Binarios: $installDir"
    Write-Host 'Interface grafica: Menu Iniciar > WinSchedulerOptimized (pede elevacao).'
    Write-Host "CLI (em um terminal elevado): & `"$installedExe`" list"
    Write-Host 'Para atualizar, execute install.ps1 de um pacote mais novo; os dados sao mantidos.'
    exit 0
} catch {
    Write-Host "[ERRO] $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
