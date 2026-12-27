<#
.SYNOPSIS
  Desinstala o LarpMac por usuário: restaura o Windows (registro) usando
  os backups gravados pelo instalador, remove os atalhos do Menu Iniciar
  e apaga %LOCALAPPDATA%\Programs\LarpMac.

.NOTES
  Se o LarpMacSetup.exe ainda estiver presente, ele é executado com
  --desinstalar primeiro (é ele quem conhece os backups em ajustes.txt).
  Nenhuma chave fora de HKCU é tocada, então nada aqui pede elevação.
#>
$ErrorActionPreference = 'Stop'
$destino = Join-Path $env:LOCALAPPDATA 'Programs\LarpMac'
$menuDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs\LarpMac'

Write-Host "Desinstalando o LarpMac de: $destino"

$setup = Join-Path $destino 'LarpMacSetup.exe'
if (Test-Path $setup) {
    Write-Host "Restaurando o registro com LarpMacSetup.exe --desinstalar ..."
    try {
        & $setup --desinstalar
    } catch {
        Write-Warning "LarpMacSetup.exe falhou ($($_.Exception.Message)). Seguindo com a remoção manual."
    }
} else {
    Write-Warning "LarpMacSetup.exe não encontrado; os backups de registro não serão restaurados por aqui."
}

if (Test-Path $menuDir) { Remove-Item $menuDir -Recurse -Force }

# Trava de segurança: só apaga o caminho esperado.
$esperado = [System.IO.Path]::GetFullPath($destino)
if (Test-Path $destino -PathType Container) {
    if ($esperado -eq [System.IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs\LarpMac'))) {
        Remove-Item $destino -Recurse -Force
    }
}

Write-Host ""
Write-Host "LarpMac desinstalado. Se a barra de tarefas/shell não voltar ao normal,"
Write-Host "reinicie a sessão ou execute:  taskkill /f /im explorer.exe ; start explorer.exe"
