# Construit Moskito pour Windows (win-x64) — binaire Rust de crates/moskito-app.
#
#   .\packaging\rust\build-windows.ps1 [-Version <ver>] [-Installer]
#
# Sorties :
#   publish\Moskito-win-rust\                        application (Moskito.exe)
#   packaging\dist\moskito-<version>-win-x64.zip     archive portable
#   packaging\dist\moskito-<version>-win-x64-setup.exe   (avec -Installer)
#
# Étapes : cargo build --release -p moskito-app (cible hôte MSVC),
#          copie du binaire, archive zip, puis Inno Setup si demandé et présent
#          (iscc packaging\windows\moskito-rust.iss).
#
# Variables : MOSKITO_VERSION (défaut : version de crates\moskito-app\Cargo.toml),
#             CARGO (défaut : %USERPROFILE%\.cargo\bin\cargo.exe puis PATH).
# Idempotent : relançable à tout moment, les sorties sont remplacées.
# Voir docs/rust-packaging.md (variante cross mingw : build-windows-cross.sh).
param(
    [string]$Version = $env:MOSKITO_VERSION,
    [switch]$Installer
)

$ErrorActionPreference = "Stop"
$Root = (Resolve-Path (Join-Path $PSScriptRoot "..\..")).Path
Set-Location $Root

$AppToml = Join-Path $Root "crates\moskito-app\Cargo.toml"
$Dist = Join-Path $Root "packaging\dist"

# --- Outils ---------------------------------------------------------------- #
if (-not $env:CARGO) {
    $UserCargo = Join-Path $env:USERPROFILE ".cargo\bin\cargo.exe"
    if (Test-Path $UserCargo) { $env:CARGO = $UserCargo } else { $env:CARGO = "cargo" }
}
$Cargo = $env:CARGO
if (-not (Get-Command $Cargo -ErrorAction SilentlyContinue)) {
    Write-Error "ERREUR : cargo introuvable — installer rustup (https://rustup.rs)."
}

if (-not (Test-Path $AppToml)) {
    Write-Error @"
ERREUR : crate « crates/moskito-app » introuvable dans le workspace Cargo.

Le script cible le binaire « Moskito.exe » produit par :
    cargo build --release -p moskito-app

L'application Rust (UI egui) n'est pas encore presente dans le depot :
revenir quand crates/moskito-app/ existe (voir docs/rust.md).
"@
}

if (-not $Version) {
    $Match = Select-String -Path $AppToml -Pattern '^version\s*=\s*"([^"]+)"' |
        Select-Object -First 1
    if ($Match) { $Version = $Match.Matches[0].Groups[1].Value }
}
if (-not $Version) { $Version = "0.1.0" }

# --- 1. Compilation --------------------------------------------------------- #
Write-Host "== 1/4 cargo build --release -p moskito-app =="
& $Cargo build --release -p moskito-app
if ($LASTEXITCODE -ne 0) { Write-Error "ERREUR : cargo build a echoue ($LASTEXITCODE)." }

$Exe = $null
foreach ($Name in @("Moskito.exe", "moskito-app.exe")) {
    $Candidate = Join-Path $Root "target\release\$Name"
    if (Test-Path $Candidate) { $Exe = $Candidate; break }
}
if (-not $Exe) {
    Write-Error "ERREUR : binaire introuvable dans target\release\ (Moskito.exe ou moskito-app.exe)."
}

# --- 2. Arborescence de l'application --------------------------------------- #
Write-Host "== 2/4 arborescence publish\Moskito-win-rust =="
$App = Join-Path $Root "publish\Moskito-win-rust"
if (Test-Path $App) { Remove-Item -Recurse -Force $App }
New-Item -ItemType Directory -Path $App | Out-Null
Copy-Item $Exe (Join-Path $App "Moskito.exe")
$License = Join-Path $Root "LICENSE"
if (Test-Path $License) { Copy-Item $License (Join-Path $App "LICENSE") }
Copy-Item (Join-Path $Root "THIRD-PARTY-LICENSES.txt") $App
Copy-Item (Join-Path $Root "licenses\GPL-3.0.txt") $App

# --- 3. Archive zip portable ------------------------------------------------ #
Write-Host "== 3/4 archive zip =="
New-Item -ItemType Directory -Force -Path $Dist | Out-Null
$Stage = Join-Path $Root "publish\.win-stage-rust"
if (Test-Path $Stage) { Remove-Item -Recurse -Force $Stage }
$StageApp = Join-Path $Stage "moskito-$Version"
New-Item -ItemType Directory -Path $StageApp | Out-Null
Copy-Item (Join-Path $App "*") $StageApp
$Zip = Join-Path $Dist "moskito-$Version-win-x64.zip"
Compress-Archive -Path $StageApp -DestinationPath $Zip -Force
Remove-Item -Recurse -Force $Stage
Write-Host "   ZIP : $Zip"

# --- 4. Installateur Inno Setup (optionnel) --------------------------------- #
if ($Installer) {
    Write-Host "== 4/4 installateur Inno Setup =="
    $Iscc = $null
    $Cmd = Get-Command "iscc" -ErrorAction SilentlyContinue
    if ($Cmd) {
        $Iscc = $Cmd.Source
    } else {
        foreach ($Dir in @("${env:ProgramFiles(x86)}\Inno Setup 6", "$env:ProgramFiles\Inno Setup 6")) {
            $Candidate = Join-Path $Dir "ISCC.exe"
            if (Test-Path $Candidate) { $Iscc = $Candidate; break }
        }
    }
    if (-not $Iscc) {
        Write-Error "ERREUR : Inno Setup 6 introuvable (iscc) — installer Inno Setup ou retirer -Installer."
    }
    & $Iscc "/DMyAppVersion=$Version" (Join-Path $Root "packaging\windows\moskito-rust.iss")
    if ($LASTEXITCODE -ne 0) { Write-Error "ERREUR : iscc a echoue ($LASTEXITCODE)." }
    Write-Host "   SETUP : $(Join-Path $Dist "moskito-$Version-win-x64-setup.exe")"
} else {
    Write-Host "== 4/4 installateur Inno Setup : ignore (passer -Installer pour le construire) =="
}

Write-Host "Termine : $Zip"
