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
    Pasta de dados do WinSchedulerOptimized. Padrao: $env:ProgramData\WinSchedulerOptimized.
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

# Nome antigo do produto: so existe aqui, para migrar instalacoes anteriores a mudanca de nome.
$nomeAntigo = 'ScriptRunner'
$dadosPadraoAntigo = Join-Path $env:ProgramData $nomeAntigo
$dadosPadrao = Join-Path $env:ProgramData 'WinSchedulerOptimized'

# Pasta de dados registrada no servico antigo (--data-dir), ou a padrao dele.
function Get-DadosAntigos($servico) {
    if ($servico -and $servico.PathName -match '--data-dir\s+(?:"([^"]+)"|(\S+))') {
        $pasta = if ($Matches[1]) { $Matches[1] } else { $Matches[2] }
        return $pasta.TrimEnd('\')
    }
    return $dadosPadraoAntigo
}

# Renomeia o banco e, se o destino for outro, move a pasta. O banco vem primeiro (e o arquivo principal por
# ultimo) para que uma nova execucao continue de onde uma falha parou.
function Move-DadosAntigos([string]$origem, [string]$destino) {
    if (-not (Test-Path -LiteralPath $origem)) { return }
    if ((Get-Item -LiteralPath $origem -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) {
        throw "$origem e um link; os dados antigos nao foram migrados."
    }
    $mover = $origem -ine $destino
    if ($mover -and (Test-Path -LiteralPath $destino)) {
        Write-Warning "$destino ja existe; os dados antigos foram mantidos em $origem e nao foram migrados."
        return
    }
    if (-not (Test-Path -LiteralPath (Join-Path $origem 'win-scheduler-optimized.db'))) {
        foreach ($sufixo in @('-wal', '-shm', '')) {
            $banco = Join-Path $origem "scriptrunner.db$sufixo"
            if (Test-Path -LiteralPath $banco) {
                Rename-Item -LiteralPath $banco -NewName "win-scheduler-optimized.db$sufixo"
            }
        }
    }
    if ($mover) { Move-Item -LiteralPath $origem -Destination $destino }
    Write-Host "Dados da instalacao antiga migrados para $destino."
}

try {
    $src = Join-Path $PSScriptRoot 'win-scheduler-optimized.exe'
    if (-not (Test-Path -LiteralPath $src)) {
        throw 'win-scheduler-optimized.exe nao encontrado ao lado deste script.'
    }
    $guiSrc = Join-Path $PSScriptRoot 'win-scheduler-optimized-gui.exe'
    if (-not (Test-Path -LiteralPath $guiSrc)) {
        Write-Warning 'win-scheduler-optimized-gui.exe nao encontrado ao lado deste script; a interface grafica nao sera instalada.'
    }

    Write-Host '[1/4] Removendo instalacao anterior (os dados sao mantidos)...'
    if (Test-Path -LiteralPath $installedExe) {
        & $installedExe service uninstall | Out-Null
    } else {
        & $src service uninstall | Out-Null
    }

    $servicoAntigo = Get-CimInstance -ClassName Win32_Service -Filter "Name='$nomeAntigo'"
    if ($servicoAntigo) {
        Write-Host "Parando o servico antigo ($nomeAntigo)..."
        Stop-Service -Name $nomeAntigo -Force
        if ($servicoAntigo.ProcessId) {
            # O servico informa "parado" um pouco antes de o processo soltar os arquivos.
            Wait-Process -Id $servicoAntigo.ProcessId -Timeout 30 -ErrorAction SilentlyContinue
        }
    }
    $dadosAntigos = Get-DadosAntigos $servicoAntigo
    if (-not $DataDir) {
        if ($dadosAntigos -ieq $dadosPadraoAntigo) {
            Move-DadosAntigos $dadosAntigos $dadosPadrao
        } else {
            # Pasta escolhida pelo usuario na instalacao antiga: continua no mesmo lugar.
            Move-DadosAntigos $dadosAntigos $dadosAntigos
            $DataDir = $dadosAntigos
        }
    } elseif ($DataDir.TrimEnd('\') -ieq $dadosAntigos) {
        Move-DadosAntigos $dadosAntigos $dadosAntigos
    } elseif (Test-Path -LiteralPath $dadosAntigos) {
        Write-Warning "Os dados antigos continuam em $dadosAntigos; como -DataDir aponta para outra pasta, eles nao foram migrados."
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
        throw "win-scheduler-optimized.exe nao foi copiado para $installDir."
    }

    # So depois de o servico novo existir: ate aqui, uma falha ainda permite repetir a migracao.
    if ($servicoAntigo) {
        & sc.exe delete $nomeAntigo | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "Falha ao remover o servico antigo $nomeAntigo (codigo $LASTEXITCODE)."
        }
    }
    foreach ($resto in @(
            (Join-Path $env:ProgramFiles $nomeAntigo),
            (Join-Path $env:ProgramData "Microsoft\Windows\Start Menu\Programs\$nomeAntigo.lnk"))) {
        if (Test-Path -LiteralPath $resto) {
            Remove-Item -LiteralPath $resto -Recurse -Force -ErrorAction SilentlyContinue
            if (Test-Path -LiteralPath $resto) {
                Write-Warning "Nao foi possivel remover $resto (em uso?). Apague manualmente."
            }
        }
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
        $atalho.Description = 'WinSchedulerOptimized - gerenciador de scripts'
        $atalho.Save()
    } else {
        Write-Warning 'win-scheduler-optimized-gui.exe nao instalado; atalho nao criado.'
    }

    $dadosDir = if ($DataDir) { $DataDir } else { $dadosPadrao }

    Write-Host ''
    Write-Host 'Status do servico:'
    & $installedExe service status
    Write-Host ''
    Write-Host 'Instalacao concluida.'
    Write-Host "Binarios: $installDir"
    Write-Host "Dados: $dadosDir"
    Write-Host 'Interface grafica: Menu Iniciar > WinSchedulerOptimized (pede elevacao).'
    Write-Host "CLI (em um terminal elevado): & `"$installedExe`" list"
    Write-Host 'Para atualizar, execute install.ps1 de um pacote mais novo; os dados sao mantidos.'
    exit 0
} catch {
    Write-Host "[ERRO] $($_.Exception.Message)" -ForegroundColor Red
    exit 1
}
