<#
.SYNOPSIS
  Compila o LarpMac (todas as crates, release MSVC) e monta a pasta
  pronta para distribuir em dist\LarpMac\ (binários + scripts do instalador).

.REQUISITOS
  - Windows 10/11 x64 com o Windows SDK
  - Rust (rustup) com o target MSVC:  rustup target add x86_64-pc-windows-msvc
  - Visual Studio Build Tools (linker MSVC) ou o toolchain completo

.USO
  .\build-rust.ps1            compila e monta dist\LarpMac
  .\build-rust.ps1 -SomenteCompilar   só compila (sem montar dist)
#>
param(
    [switch]$SomenteCompilar
)

$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw "cargo não encontrado no PATH. Instale o Rust com https://rustup.rs e reabra o PowerShell."
}

Write-Host "Compilando o workspace (release)..."
& cargo build --release --workspace
if ($LASTEXITCODE -ne 0) { throw "cargo build falhou (código $LASTEXITCODE)." }

if ($SomenteCompilar) {
    Write-Host "Compilação concluída. Binários em target\release\"
    return
}

# Monta dist\LarpMac com todos os artefatos LarpMac*.
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { Join-Path $PSScriptRoot 'target' }
$release   = Join-Path $targetDir 'release'
$dist      = Join-Path $PSScriptRoot 'dist\LarpMac'
New-Item -ItemType Directory -Force -Path $dist | Out-Null

Get-ChildItem $release -Filter 'LarpMac*.exe' | ForEach-Object { Copy-Item $_.FullName $dist -Force }
Get-ChildItem $release -Filter 'LarpMac*.dll' | ForEach-Object { Copy-Item $_.FullName $dist -Force }
Copy-Item (Join-Path $PSScriptRoot 'instalador\*') $dist -Force -Recurse

Write-Host ""
Write-Host "Concluído. Pacote pronto em: $dist"
Write-Host "Instale rodando $dist\LarpMacSetup.exe (assistente) ou:"
Write-Host "  powershell -ExecutionPolicy Bypass -File ""$dist\instalar.ps1"" -Modo completo"
