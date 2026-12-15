<#
.SYNOPSIS
    Instala o pacote de verdade e confere o resultado. Usado pelo workflow de release.
.DESCRIPTION
    APAGA a instalacao e os dados do WinSchedulerOptimized e do ScriptRunner desta maquina:
    use so em maquina descartavel. Precisa de administrador.
.PARAMETER Method
    zip (install.ps1 e uninstall.ps1) ou setup (o executavel instalador).
.PARAMETER PackageDir
    Pasta com o .zip e o -setup.exe.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)][ValidateSet('zip', 'setup')][string]$Method,
    [Parameter(Mandatory)][string]$PackageDir
)

$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest

$programs = "$env:ProgramFiles\WinSchedulerOptimized"
$exe = "$programs\win-scheduler-optimized.exe"
$data = "$env:ProgramData\WinSchedulerOptimized"
$customData = 'C:\wso dados'
$oldPrograms = "$env:ProgramFiles\ScriptRunner"
$oldData = "$env:ProgramData\ScriptRunner"
$shortcut = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\WinSchedulerOptimized.lnk"
$uninstallKey = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
$work = 'C:\wso-smoke'

function Get-Package([string]$filter) {
    $found = @(Get-ChildItem $PackageDir -Filter $filter)
    if ($found.Count -ne 1) { throw "expected one $filter in $PackageDir, found $($found.Count)" }
    return $found[0].FullName
}

function Invoke-Setup([string]$file, [string[]]$arguments) {
    $log = "$work\inno.log"
    Remove-Item $log -Force -ErrorAction SilentlyContinue
    $process = Start-Process $file -ArgumentList ($arguments + @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$log")) -Wait -PassThru
    if ($process.ExitCode -ne 0) {
        Get-Content $log -ErrorAction SilentlyContinue | Out-Host
        throw "$file failed with exit code $($process.ExitCode)"
    }
}

function Install {
    if ($Method -eq 'setup') {
        Invoke-Setup (Get-Package '*-setup.exe') @()
    } else {
        powershell -ExecutionPolicy Bypass -File "$work\pkg\install.ps1" | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "install.ps1 failed with exit code $LASTEXITCODE" }
    }
}

# Keeps the data.
function Uninstall {
    if ($Method -eq 'setup') {
        Invoke-Setup "$programs\unins000.exe" @()
        # The uninstaller hands over to a copy of itself, which may outlive it by a moment.
        for ($i = 0; $i -lt 40 -and (Test-Path $programs); $i++) { Start-Sleep -Milliseconds 500 }
    } else {
        powershell -ExecutionPolicy Bypass -File "$work\pkg\uninstall.ps1" | Out-Host
        if ($LASTEXITCODE -ne 0) { throw "uninstall.ps1 failed with exit code $LASTEXITCODE" }
    }
}

# PowerShell does not stop on native command failures.
function Run {
    $out = & $exe @args | Out-String
    Write-Host $out
    if ($LASTEXITCODE -ne 0) { throw "win-scheduler-optimized $($args -join ' ') failed with exit code $LASTEXITCODE" }
    return $out
}

function Assert-Contains([string]$text, [string]$needle) {
    if (-not $text.Contains($needle)) { throw "expected output to contain '$needle' but got: $text" }
}

function Assert-Gone([string[]]$paths) {
    foreach ($path in $paths) { 
        if (Test-Path $path) {
            Get-ChildItem $path -Recurse -Force | Out-Host
            throw "$path still exists"
        }
    }
}

function Assert-Installed([string]$dataDir) {
    foreach ($path in @($exe, "$programs\win-scheduler-optimized-gui.exe", $shortcut)) {
        if (-not (Test-Path $path)) { throw "$path was not installed" }
    }
    Assert-Contains (Run service status) 'running'
    $service = Get-CimInstance Win32_Service -Filter "Name='WinSchedulerOptimized'"
    Assert-Contains $service.PathName $dataDir
}

# Turns the data of the installation just removed into a ScriptRunner (old name) installation.
function New-OldInstallation([string]$from, [string]$to) {
    Move-Item $from $to
    Get-ChildItem $to -Filter 'win-scheduler-optimized.db*' |
        Rename-Item -NewName { $_.Name -replace '^win-scheduler-optimized', 'scriptrunner' }
    if (-not (Test-Path "$to\scriptrunner.db")) { throw 'the old database was not set up' }
    New-Item -ItemType Directory $oldPrograms | Out-Null
    Copy-Item "$work\pkg\win-scheduler-optimized.exe" "$oldPrograms\scriptrunner.exe"
    New-Service -Name ScriptRunner -BinaryPathName "`"$oldPrograms\scriptrunner.exe`" service run --data-dir `"$to`"" | Out-Null
}

function Assert-OldInstallationGone {
    if (Get-Service ScriptRunner -ErrorAction SilentlyContinue) { throw 'the old service still exists' }
    Assert-Gone $oldPrograms, $oldData
}

New-Item -ItemType Directory -Force $work | Out-Null
Expand-Archive (Get-Package '*.zip') "$work\pkg" -Force
Set-Content "$work\hello.bat" -Encoding ascii -Value @('@echo off', 'echo hello-from-pkg')

Write-Host "=== $Method`: fresh installation"
Install
Assert-Installed $data
Run add Hello "$work\hello.bat" | Out-Null
Assert-Contains (Run run Hello) 'hello-from-pkg'

Write-Host '=== upgrade over a running service'
Install
Assert-Installed $data
Assert-Contains (Run list) 'Hello'

Write-Host '=== from ScriptRunner, default data directory'
Uninstall
New-OldInstallation $data $oldData
Install
Assert-Installed $data
Assert-Contains (Run list) 'Hello'
Assert-OldInstallationGone

Write-Host '=== from ScriptRunner, data directory chosen by the user'
Uninstall
New-OldInstallation $data $customData
Install
Assert-Installed $customData
Assert-Contains (Run list) 'Hello'
Assert-OldInstallationGone

Write-Host '=== an upgrade keeps the data directory in use'
Install
Assert-Installed $customData
Assert-Contains (Run list) 'Hello'

Write-Host '=== an open window stops the upgrade before anything changes'
$lock = [IO.File]::Open("$programs\win-scheduler-optimized-gui.exe", 'Open', 'Read', 'Read')
try {
    $refused = $false
    try { Install } catch { $refused = $true }
    if (-not $refused) { throw 'the installer went ahead with the window open' }
} finally {
    $lock.Dispose()
}
Assert-Installed $customData

if ($Method -eq 'setup') {
    if (-not (Get-ItemProperty $uninstallKey | Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -like 'WinSchedulerOptimized*' })) {
        throw 'the program is not listed under installed apps'
    }
}

Write-Host '=== uninstall'
Uninstall
Assert-Gone $programs, $shortcut
if (Get-Service WinSchedulerOptimized -ErrorAction SilentlyContinue) { throw 'the service still exists' }
if (-not (Test-Path "$customData\win-scheduler-optimized.db")) { throw 'uninstalling removed the data' }
if ($Method -eq 'zip') {
    powershell -ExecutionPolicy Bypass -File "$work\pkg\uninstall.ps1" -PurgeData -Force -DataDir "$customData" | Out-Host
    Assert-Gone $customData
}
Write-Host "=== $Method`: all good"
