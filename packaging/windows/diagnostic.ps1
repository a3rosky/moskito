# Moskito — script de diagnostic Windows (à exécuter sur la machine concernée).
# Rassemble les informations utiles au dépannage dans un dossier :
#   version de Windows, journal d'événements (Moskito/.NET), GPU, tentative de
#   lancement avec capture des erreurs. Aucune donnée n'est envoyée : le dossier
#   reste local, c'est à vous de le transmettre au support.
#
# Lancement : clic droit → « Exécuter avec PowerShell » (ou diagnostic.bat).
# Sortie : %TEMP%\moskito-diagnostic-<date>\  (à compresser et transmettre).

$ErrorActionPreference = "Continue"
$out = Join-Path $env:TEMP ("moskito-diagnostic-" + (Get-Date -Format "yyyyMMdd-HHmm"))
New-Item -ItemType Directory -Path $out | Out-Null

function Save($name, $script) {
    try { & $script | Out-File -Encoding utf8 (Join-Path $out $name) }
    catch { "ERREUR : $($_.Exception.Message)" | Out-File -Encoding utf8 (Join-Path $out $name) }
}

# 1. Système
Save "systeme.txt" {
    "Date : $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
    "Windows : $([Environment]::OSVersion.VersionString) (build $([Environment]::OSVersion.Version.Build))"
    "Edition : $((Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').DisplayVersion)"
    "64 bits : $([Environment]::Is64BitOperatingSystem)"
    "Utilisateur : $([Environment]::UserName)"
    "Nom de machine : $([Environment]::MachineName)"
    "Mémoire : $([math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory/1GB,1)) Go"
}

# 2. GPU / rendu
Save "gpu.txt" { Get-CimInstance Win32_VideoController | Format-List Name, DriverVersion, DriverDate, AdapterRAM }

# 3. .NET installé (si app framework-dependent)
Save "dotnet.txt" { dotnet --list-runtimes 2>&1 }

# 4. Journal d'événements : Moskito, .NET, erreurs d'application récentes
Save "evenements-moskito.txt" {
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = (Get-Date).AddDays(-3) } |
        Where-Object { $_.Message -match 'Moskito|Avalonia|\.NET Runtime|coreclr' } |
        Select-Object -First 40 TimeCreated, Id, LevelDisplayName, ProviderName, Message |
        Format-List
}
Save "evenements-systeme.txt" {
    Get-WinEvent -FilterHashtable @{ LogName = 'System'; Level = 1, 2; StartTime = (Get-Date).AddDays(-3) } |
        Select-Object -First 30 TimeCreated, Id, ProviderName, Message | Format-List
}

# 5. Tentative de lancement de Moskito (si présent) + capture de la sortie
$exe = Get-ChildItem -Path "$env:LOCALAPPDATA", "$env:ProgramFiles", "${env:ProgramFiles(x86)}", "$env:USERPROFILE\Downloads", "$env:USERPROFILE\Desktop" `
        -Filter "Moskito.exe" -Recurse -ErrorAction SilentlyContinue -Depth 3 | Select-Object -First 1
if ($exe) {
    Save "lancement.txt" {
        "Exécutable : $($exe.FullName)"
        "Version : $($exe.VersionInfo.FileVersion)"
        "Signature : $($exe.VersionInfo.CompanyName) / $($exe.VersionInfo.FileDescription)"
        "Tentative de lancement (5 s)…"
        $p = Start-Process -FilePath $exe.FullName -PassThru -RedirectStandardOutput "$out\moskito-stdout.txt" -RedirectStandardError "$out\moskito-stderr.txt"
        Start-Sleep -Seconds 5
        if ($p.HasExited) { "Terminé immédiatement, code de sortie : $($p.ExitCode)" }
        else { "L'application tourne toujours (PID $($p.Id)) — arrêt de la capture." ; Stop-Process -Id $p.Id -Force }
    }
} else {
    "Aucun Moskito.exe trouvé sur cette machine." | Out-File -Encoding utf8 (Join-Path $out "lancement.txt")
}

# 6. État des outils externes (RDP standard, PuTTY)
Save "outils.txt" {
    foreach ($tool in @("mstsc.exe", "putty.exe", "puttygen.exe", "wfreerdp3.exe", "wfreerdp.exe", "vncviewer.exe", "tvnviewer.exe", "bw.exe")) {
        $cmd = Get-Command $tool -ErrorAction SilentlyContinue
        if ($cmd) { "$tool : $($cmd.Source)" } else { "$tool : absent" }
    }
}

# 7. Empreinte du dossier (liste des fichiers produits)
Get-ChildItem $out | Format-Table Name, Length | Out-File -Encoding utf8 (Join-Path $out "sommaire.txt")

Write-Host ""
Write-Host "Diagnostic collecté dans : $out"
Write-Host "Compressez ce dossier (clic droit → Envoyer vers → Dossier compressé) puis transmettez-le."
