<# 
.SYNOPSIS
  Instala o LarpMac por usuário (sem administrador) copiando os binários
  desta pasta para %LOCALAPPDATA%\Programs\LarpMac e criando atalhos no
  Menu Iniciar. Alternativa em script ao assistente LarpMacSetup.exe.

.PARAMETER Modo
  completo      shell + barras de título + aplicativos (padrão)
  apps          só aplicativos (Finder + apps)
  titulos       só barras de título (shell + DLLs de título/gancho)
  apps_titulos  aplicativos + barras de título (sem substituir o shell)

.NOTES
  As marcas de registro (Finder padrão, redirecionamento do ms-settings,
  substituição do shell do Explorer) são aplicadas pelo LarpMacSetup.exe
  (GUI ou --instalar), que guarda backups reversíveis em ajustes.txt.
  Este script cuida de copiar arquivos, atalhos e o modo.txt.
#>
param(
    [ValidateSet('completo','apps','titulos','apps_titulos')]
    [string]$Modo = 'completo'
)

$ErrorActionPreference = 'Stop'
$destino = Join-Path $env:LOCALAPPDATA 'Programs\LarpMac'
$origem  = $PSScriptRoot

$temShellExe = $Modo -ne 'apps'                       # shell roda nos modos com títulos
$temTitulos  = $Modo -in @('completo','titulos','apps_titulos')
$temApps     = $Modo -in @('completo','apps','apps_titulos')

# LarpMacSetup.exe / LarpMacSettings.exe sempre acompanham a instalação.
$arquivos = @('LarpMacSetup.exe', 'LarpMacSettings.exe')
if ($temShellExe) { $arquivos += 'LarpMacShell.exe' }
if ($temTitulos)  { $arquivos += @('LarpMacWindow.dll','LarpMacWindow32.dll','LarpMacGancho.dll','LarpMacGancho32.dll') }
if ($temApps) {
    $arquivos += @(
        'LarpMacFinder.exe','LarpMacCalculator.exe','LarpMacNotes.exe','LarpMacTerminal.exe',
        'LarpMacActivityMonitor.exe','LarpMacClock.exe','LarpMacCalendar.exe','LarpMacWeather.exe',
        'LarpMacPhotos.exe','LarpMacPreview.exe','LarpMacTextEdit.exe','LarpMacMusic.exe',
        'LarpMacReminders.exe','LarpMacContacts.exe','LarpMacAppStore.exe','LarpMacForceQuit.exe',
        'LarpMacScreenshot.exe','LarpMacMaps.exe','LarpMacSafari.exe'
    )
}

New-Item -ItemType Directory -Force -Path $destino | Out-Null
foreach ($f in $arquivos) {
    $src = Join-Path $origem $f
    if (Test-Path $src) {
        Copy-Item $src (Join-Path $destino $f) -Force
        Write-Host "  copiado  $f"
    } else {
        Write-Warning "arquivo não encontrado ao lado do script: $f (compile com build-rust.ps1 antes)"
    }
}

# modo.txt: lido pelo shell/setup na inicialização
Set-Content -Path (Join-Path $destino 'modo.txt') -Value $Modo -Encoding ASCII

# Atalhos no Menu Iniciar (pasta "LarpMac")
$menuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\LarpMac'
New-Item -ItemType Directory -Force -Path $menuDir | Out-Null
$shell = New-Object -ComObject WScript.Shell
function Novo-Atalho([string]$rotulo, [string]$exe, [string]$args = '') {
    $lnk = $shell.CreateShortcut((Join-Path $menuDir "$rotulo.lnk"))
    $lnk.TargetPath = Join-Path $destino $exe
    $lnk.Arguments  = $args
    $lnk.WorkingDirectory = $destino
    $lnk.Save()
}
if ($temShellExe) { Novo-Atalho 'LarpMac' 'LarpMacShell.exe' }
if ($temApps) {
    Novo-Atalho 'Finder' 'LarpMacFinder.exe'
    Novo-Atalho 'Safari' 'LarpMacSafari.exe'
    Novo-Atalho 'Terminal' 'LarpMacTerminal.exe'
}
Novo-Atalho 'Ajustes do LarpMac' 'LarpMacSettings.exe'
Novo-Atalho 'Desinstalar o LarpMac' 'LarpMacSetup.exe' '--desinstalar'

Write-Host ""
Write-Host "LarpMac instalado em: $destino (modo: $Modo)"
Write-Host "Para aplicar as marcas de registro (Finder padrão etc.) e concluir,"
Write-Host "rode o LarpMacSetup.exe (ou: LarpMacSetup.exe --instalar)."
