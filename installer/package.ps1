<#
.SYNOPSIS
    Gera o instalador executavel e o zip do WinSchedulerOptimized, cada um com seu SHA256.
.DESCRIPTION
    Executado na maquina de build (nao precisa de administrador). Compila os
    binarios em release, monta a pasta de staging com os binarios, os scripts
    de instalacao, o README e a LICENSE, e gera o zip, o instalador executavel
    (com o Inno Setup 6.4 ou mais novo) e os arquivos .sha256.
.PARAMETER OutDir
    Pasta de saida. Padrao: pasta dist ao lado da pasta installer.
.PARAMETER NoBuild
    Nao executa cargo build; usa os binarios ja existentes em target\release.
.PARAMETER NoSetup
    Nao gera o instalador executavel (dispensa o Inno Setup).
.EXAMPLE
    powershell -ExecutionPolicy Bypass -File .\package.ps1
.EXAMPLE
    powershell -File .\package.ps1 -NoBuild -OutDir D:\pacotes
#>
#Requires -Version 5.1
[CmdletBinding()]
param(
    [string]$OutDir,
    [switch]$NoBuild,
    [switch]$NoSetup
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

# $PSScriptRoot is empty inside param() defaults on Windows PowerShell 5.1, so the folders are
# resolved here. $MyInvocation is a fallback for hosts that leave it empty here too.
$scriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { Split-Path -Parent $MyInvocation.MyCommand.Path }
$root = (Resolve-Path (Join-Path $scriptDir '..')).Path
if (-not $OutDir) { $OutDir = Join-Path $root 'dist' }
# Absoluta: o Inno Setup resolve caminhos relativos a partir da pasta do .iss.
$OutDir = (New-Item -ItemType Directory -Path $OutDir -Force).FullName

# Antes de compilar, para nao descobrir so no fim que falta o Inno Setup.
$iscc = $null
if (-not $NoSetup) {
    $candidatos = @(
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty Source),
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "$env:ProgramFiles\Inno Setup 6\ISCC.exe",
        "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe"
    )
    $iscc = $candidatos | Where-Object { $_ -and (Test-Path -LiteralPath $_) } | Select-Object -First 1
    if (-not $iscc) {
        throw 'Inno Setup 6 nao encontrado. Instale com "winget install JRSoftware.InnoSetup" ou use -NoSetup.'
    }
}

# Le a versao do [workspace.package] em Cargo.toml (primeira linha 'version = "..."').
$versao = $null
foreach ($linha in Get-Content -LiteralPath (Join-Path $root 'Cargo.toml')) {
    if ($linha -match '^version\s*=\s*"([^"]+)"') {
        $versao = $Matches[1]
        break
    }
}
if (-not $versao) {
    throw 'Versao nao encontrada em Cargo.toml.'
}

if (-not $NoBuild) {
    Write-Host 'Compilando (cargo build --release)...'
    Push-Location $root
    try {
        cargo build --locked --release -p win-scheduler-optimized-service -p win-scheduler-optimized-gui
        if ($LASTEXITCODE -ne 0) {
            throw "cargo build falhou (codigo $LASTEXITCODE)."
        }
    } finally {
        Pop-Location
    }
}

$nome = "WinSchedulerOptimized-$versao-x64"
$staging = Join-Path $OutDir $nome
$zip = Join-Path $OutDir "$nome.zip"

if (Test-Path -LiteralPath $staging) {
    Remove-Item -LiteralPath $staging -Recurse -Force
}
New-Item -ItemType Directory -Path $staging -Force | Out-Null

$release = Join-Path $root 'target\release'
foreach ($binario in @('win-scheduler-optimized.exe', 'win-scheduler-optimized-gui.exe')) {
    $origem = Join-Path $release $binario
    if (-not (Test-Path -LiteralPath $origem)) {
        throw "Binario nao encontrado: $origem"
    }
    Copy-Item -LiteralPath $origem -Destination $staging
}

$extras = @(
    (Join-Path $scriptDir 'install.ps1'),
    (Join-Path $scriptDir 'uninstall.ps1'),
    (Join-Path $scriptDir 'README-INSTALL.txt'),
    (Join-Path $root 'LICENSE')
)
foreach ($arquivo in $extras) {
    Copy-Item -LiteralPath $arquivo -Destination $staging
}

if (Test-Path -LiteralPath $zip) {
    Remove-Item -LiteralPath $zip -Force
}
Compress-Archive -Path (Join-Path $staging '*') -DestinationPath $zip -Force

$pacotes = @($zip)

if ($iscc) {
    & $iscc /Q "/DAppVersion=$versao" "/DOutDir=$OutDir" (Join-Path $scriptDir 'setup.iss')
    if ($LASTEXITCODE -ne 0) {
        throw "O Inno Setup falhou (codigo $LASTEXITCODE)."
    }
    $pacotes += Join-Path $OutDir "$nome-setup.exe"
}

foreach ($pacote in $pacotes) {
    $hash = (Get-FileHash -LiteralPath $pacote -Algorithm SHA256).Hash.ToLower()
    Set-Content -LiteralPath "$pacote.sha256" -Value "$hash  $(Split-Path -Leaf $pacote)" -Encoding ASCII
    Write-Host "Pacote gerado: $pacote"
    Write-Host "SHA256: $hash"
}
