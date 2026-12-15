<#
.SYNOPSIS
    Remove o servico WinSchedulerOptimized e os arquivos instalados.
.DESCRIPTION
    Para e remove o servico, remove o atalho do Menu Iniciar e a pasta de
    instalacao em Program Files. Os dados sao mantidos, a menos que -PurgeData
    seja informado. Deve ser executado como administrador.
.PARAMETER PurgeData
    Apaga tambem a pasta de dados (pede confirmacao, exceto com -Force).
.PARAMETER DataDir
    Pasta de dados usada na instalacao. Padrao: $env:ProgramData\WinSchedulerOptimized.
.PARAMETER Force
    Nao pede confirmacao ao apagar os dados com -PurgeData.
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\uninstall.ps1
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\uninstall.ps1 -PurgeData -Force
#>
#Requires -Version 5.1
[CmdletBinding()]
param(
    [switch]$PurgeData,
    [string]$DataDir,
    [switch]$Force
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
$shortcutPath = Join-Path $env:ProgramData 'Microsoft\Windows\Start Menu\Programs\WinSchedulerOptimized.lnk'
$dataPath = if ($DataDir) { $DataDir } else { Join-Path $env:ProgramData 'WinSchedulerOptimized' }

try {
    $srcExe = Join-Path $PSScriptRoot 'win-scheduler-optimized.exe'
    $exe = $null
    if (Test-Path -LiteralPath $installedExe) {
        $exe = $installedExe
    } elseif (Test-Path -LiteralPath $srcExe) {
        $exe = $srcExe
    }

    if ($null -eq $exe) {
        Write-Host 'Arquivos do servico (win-scheduler-optimized.exe) nao encontrados; pulando a remocao do servico.'
    } else {
        Write-Host 'Removendo o servico WinSchedulerOptimized...'
        & $exe service uninstall
        if ($LASTEXITCODE -ne 0) {
            Write-Warning "O comando 'service uninstall' retornou codigo $LASTEXITCODE. O servico talvez ja tenha sido removido; continuando."
        }
    }

    if (Test-Path -LiteralPath $shortcutPath) {
        Remove-Item -LiteralPath $shortcutPath -Force
        Write-Host 'Atalho do Menu Iniciar removido.'
    }

    if (Test-Path -LiteralPath $installDir) {
        Remove-Item -LiteralPath $installDir -Recurse -Force -ErrorAction SilentlyContinue
        if (Test-Path -LiteralPath $installDir) {
            Write-Warning "Nao foi possivel remover totalmente $installDir (arquivos em uso?)."
        } else {
            Write-Host "Pasta de instalacao removida: $installDir"
        }
    }

    if ($PurgeData) {
        if (-not (Test-Path -LiteralPath $dataPath)) {
            Write-Host "Pasta de dados nao encontrada: $dataPath"
        } else {
            $confirmado = [bool]$Force
            if (-not $Force) {
                $resposta = Read-Host "Digite SIM para apagar os dados em $dataPath"
                $confirmado = ($resposta -ceq 'SIM')
            }
            if ($confirmado) {
                Remove-Item -LiteralPath $dataPath -Recurse -Force
                Write-Host "Dados apagados: $dataPath"
            } else {
                Write-Host 'Confirmacao nao recebida; os dados foram mantidos.'
            }
        }
    } else {
        Write-Host "Os dados foram mantidos em: $dataPath"
        Write-Host 'Use -PurgeData para apagar os dados.'
    }

    Write-Host ''
    Write-Host 'Desinstalacao concluida.'
    exit 0
} catch {
    Write-Host "[ERRO] $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
