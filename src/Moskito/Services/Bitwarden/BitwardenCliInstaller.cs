using System.Diagnostics;
using System.IO.Compression;
using System.Net.Http.Headers;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Newtonsoft.Json.Linq;

namespace Moskito.Services.Bitwarden;

/// <summary>
/// Résultat d'une installation des pré-requis (CLI <c>bw</c>) : chemin installé,
/// méthode retenue, étapes expliquées en français — et, en cas d'échec, des
/// instructions manuelles claires. Les valeurs sont prêtes à afficher côté UI.
/// </summary>
public sealed record BitwardenInstallResult(
    bool Success,
    bool AlreadyInstalled,
    string? CliPath,
    string Method,
    IReadOnlyList<string> Steps,
    IReadOnlyList<string> ManualInstructions);

/// <summary>
/// Installation des pré-requis du coffre tierce (la CLI <c>bw</c>) — isolée
/// derrière une interface pour être simulée dans les tests (aucun téléchargement
/// ni élévation de privilèges en CI).
/// </summary>
public interface IBitwardenCliInstaller
{
    /// <summary>
    /// Tente d'installer la CLI <c>bw</c> et retourne un rapport structuré.
    /// N'interrompt jamais l'UI : asynchrone, annulable, chaque étape est
    /// rapportée via <paramref name="progress"/>.
    /// </summary>
    Task<BitwardenInstallResult> InstallAsync(IProgress<string>? progress, CancellationToken ct);
}

/// <summary>
/// Installation automatique de la CLI officielle Bitwarden :
/// <list type="number">
/// <item>Linux : paquet système <c>snap</c> ou <c>apt</c> si disponible (élévation
/// non interactive — jamais d'invite de mot de passe bloquante) ;</item>
/// <item>sinon téléchargement du binaire officiel depuis les <b>releases de
/// github.com/bitwarden/clients</b> (uniquement cette source), avec vérification
/// de la somme SHA-256 si la release en publie une ;</item>
/// <item>installation dans <c>~/.local/bin</c> (Linux/macOS) ou
/// <c>%LOCALAPPDATA%\Moskito\bin</c> (Windows, avec ajout au PATH utilisateur).</item>
/// </list>
/// En cas d'échec, le rapport contient les instructions manuelles à suivre.
/// </summary>
public sealed class GitHubBitwardenCliInstaller : IBitwardenCliInstaller
{
    /// <summary>API GitHub listant les releases officielles du dépôt bitwarden/clients.</summary>
    public const string ReleasesApiUrl = "https://api.github.com/repos/bitwarden/clients/releases?per_page=30";

    /// <summary>Préfixe des téléchargements officiels d'assets de release.</summary>
    public const string ReleaseDownloadPrefix = "https://github.com/bitwarden/clients/releases/download/";

    private const string ChecksumNotPublished =
        "Aucune somme SHA-256 publiée pour cette version — vérification d'intégrité ignorée " +
        "(téléchargement depuis les releases officielles de github.com/bitwarden/clients).";

    // ----- API publique (installateur) -----

    public async Task<BitwardenInstallResult> InstallAsync(IProgress<string>? progress, CancellationToken ct)
    {
        List<string> steps = [];
        try
        {
            // 1. Paquets système (Linux) : snap puis apt, puis repli téléchargement.
            if (OperatingSystem.IsLinux())
            {
                string? packaged = await TryInstallFromPackagesAsync(progress, steps, ct).ConfigureAwait(false);
                if (packaged != null)
                    return new BitwardenInstallResult(true, false, packaged, "paquet système", steps, []);
            }

            // 2. Binaire officiel depuis les releases de github.com/bitwarden/clients.
            progress?.Report("Recherche de la dernière version officielle de la CLI bw…");
            CliRelease release = await GetLatestCliReleaseAsync(ct).ConfigureAwait(false);
            steps.Add($"Version officielle retenue : cli-v{release.Version} (github.com/bitwarden/clients).");

            string platform = CurrentPlatform();
            string assetName = BuildAssetName(platform, CurrentArchitecture(), release.Version);
            string url = BuildDownloadUrl(release.Version, assetName);
            EnsureOfficialSource(url);
            steps.Add($"Téléchargement de {assetName} depuis {url}…");
            progress?.Report($"Téléchargement de {assetName}…");

            string tempZip = Path.Combine(Path.GetTempPath(), "moskito-bw-" + Guid.NewGuid().ToString("N") + ".zip");
            try
            {
                await DownloadFileAsync(url, tempZip, ct).ConfigureAwait(false);

                // Vérification d'intégrité : uniquement si la release publie une somme.
                string? expected = await GetPublishedChecksumAsync(release, assetName, ct).ConfigureAwait(false);
                if (expected != null)
                {
                    string actual = await ComputeSha256Async(tempZip, ct).ConfigureAwait(false);
                    if (!string.Equals(actual, expected, StringComparison.OrdinalIgnoreCase))
                    {
                        steps.Add($"Somme SHA-256 incohérente (attendu {expected}, obtenu {actual}) — téléchargement abandonné.");
                        progress?.Report("Vérification d'intégrité échouée — installation abandonnée.");
                        return new BitwardenInstallResult(false, false, null, "échec", steps, ManualInstructions());
                    }
                    steps.Add($"Somme SHA-256 vérifiée ({actual}).");
                }
                else
                {
                    steps.Add(ChecksumNotPublished);
                }

                string executable = ExtractExecutable(tempZip, platform, steps);
                EnsureOnPath(Path.GetDirectoryName(executable)!, platform, steps);
                progress?.Report("CLI bw installée : " + PathDisplay.Shorten(executable));
                return new BitwardenInstallResult(true, false, executable, "téléchargement officiel", steps, []);
            }
            finally
            {
                try { File.Delete(tempZip); } catch { /* fichier temporaire */ }
            }
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (Exception ex)
        {
            steps.Add("Échec de l'installation automatique : " + ex.Message);
            progress?.Report("Installation automatique impossible — instructions manuelles disponibles.");
            return new BitwardenInstallResult(false, false, null, "échec", steps, ManualInstructions());
        }
    }

    // ----- Construction d'URL et noms d'assets (purs, testés unitairement) -----

    /// <summary>
    /// Nom de l'asset officiel pour une version : <c>bw-linux-…</c>, <c>bw-macos-…</c>
    /// ou <c>bw-windows-…</c> (l'archive Windows x64 sert aussi aux machines arm64,
    /// via l'émulation). Lève <see cref="NotSupportedException"/> pour une
    /// architecture sans asset officiel.
    /// </summary>
    public static string BuildAssetName(string platform, string architecture, string version)
    {
        return (platform, architecture) switch
        {
            ("windows", _) => $"bw-windows-{version}.zip",
            ("linux", "arm64") => $"bw-linux-arm64-{version}.zip",
            ("linux", _) => $"bw-linux-{version}.zip",
            ("macos", "arm64") => $"bw-macos-arm64-{version}.zip",
            ("macos", _) => $"bw-macos-{version}.zip",
            _ => throw new NotSupportedException(
                $"Aucun binaire officiel de la CLI bw pour « {platform}/{architecture} ».")
        };
    }

    /// <summary>URL de téléchargement officielle d'un asset d'une release <c>cli-v&lt;version&gt;</c>.</summary>
    public static string BuildDownloadUrl(string version, string assetName) =>
        $"{ReleaseDownloadPrefix}cli-v{version}/{assetName}";

    /// <summary>
    /// Vrai si l'URL pointe vers les releases officielles de github.com/bitwarden/clients
    /// (téléchargement d'asset) ou son API GitHub associée (métadonnées) — et rien d'autre.
    /// </summary>
    public static bool IsOfficialSource(string url)
    {
        if (!Uri.TryCreate(url, UriKind.Absolute, out Uri? uri)) return false;
        if (!string.Equals(uri.Scheme, "https", StringComparison.OrdinalIgnoreCase)) return false;

        string path = uri.AbsolutePath;
        if (string.Equals(uri.Host, "github.com", StringComparison.OrdinalIgnoreCase))
            return path.StartsWith("/bitwarden/clients/releases/download/", StringComparison.OrdinalIgnoreCase);
        if (string.Equals(uri.Host, "api.github.com", StringComparison.OrdinalIgnoreCase))
            return path.StartsWith("/repos/bitwarden/clients/", StringComparison.OrdinalIgnoreCase);
        return false;
    }

    /// <summary>Lève une exception si l'URL n'est pas une source officielle autorisée.</summary>
    public static void EnsureOfficialSource(string url)
    {
        if (!IsOfficialSource(url))
            throw new InvalidOperationException(
                $"Téléchargement refusé — seule la source officielle github.com/bitwarden/clients est autorisée ({url}).");
    }

    /// <summary>
    /// Répertoire d'installation de la CLI pour une plateforme donnée :
    /// <c>%LOCALAPPDATA%\Moskito\bin</c> sous Windows, <c>~/.local/bin</c> ailleurs.
    /// Pur (paramètres explicites) pour être testable sur toutes les plateformes.
    /// </summary>
    public static string InstallDirectory(string platform, string localAppDataDirectory, string userHome) =>
        platform == "windows"
            ? Path.Combine(localAppDataDirectory, "Moskito", "bin")
            : Path.Combine(userHome, ".local", "bin");

    /// <summary>Nom de l'exécutable <c>bw</c> pour une plateforme donnée.</summary>
    public static string ExecutableName(string platform) => platform == "windows" ? "bw.exe" : "bw";

    /// <summary>
    /// Extrait la somme SHA-256 publiée pour <paramref name="assetFileName"/> depuis le
    /// contenu d'un fichier de sommes (lignes « &lt;somme&gt; &lt;fichier&gt; », avec
    /// ou sans « * ») ; null si aucune ligne ne correspond.
    /// </summary>
    public static string? ParsePublishedChecksum(string checksumFileContent, string assetFileName)
    {
        foreach (string rawLine in (checksumFileContent ?? string.Empty).Split('\n'))
        {
            string[] parts = rawLine.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);
            if (parts.Length < 2) continue;
            if (!IsSha256Hex(parts[0])) continue;

            string fileName = parts[1].TrimStart('*');
            if (string.Equals(Path.GetFileName(fileName), assetFileName, StringComparison.OrdinalIgnoreCase))
                return parts[0].ToLowerInvariant();
        }
        return null;
    }

    /// <summary>Instructions manuelles (FR) affichées quand l'installation automatique échoue.</summary>
    public static IReadOnlyList<string> ManualInstructions() =>
    [
        "Installation manuelle de la CLI officielle Bitwarden :",
        $"1. Téléchargez l'archive de votre système depuis {ReleaseDownloadPrefix} " +
        "(releases « cli-v… » de github.com/bitwarden/clients), par exemple « bw-linux-<version>.zip ».",
        "2. Extrayez l'exécutable « bw » dans ~/.local/bin (Linux/macOS) ou %LOCALAPPDATA%\\Moskito\\bin (Windows).",
        "3. Ajoutez ce dossier au PATH si « bw » n'est pas reconnu (sous Windows, un redémarrage de session est requis).",
        "4. Autres méthodes : « sudo snap install bw » (Linux) ou « brew install bitwarden-cli » (macOS).",
        "5. Sinon, définissez la variable d'environnement MOSKITO_BW_PATH avec le chemin complet de « bw »."
    ];

    /// <summary>Plateforme courante (« linux », « macos », « windows »).</summary>
    public static string CurrentPlatform() =>
        OperatingSystem.IsWindows() ? "windows"
        : OperatingSystem.IsMacOS() ? "macos"
        : OperatingSystem.IsLinux() ? "linux"
        : throw new NotSupportedException("Plateforme non prise en charge pour l'installation de la CLI bw.");

    /// <summary>Architecture courante (« x64 », « arm64 »).</summary>
    public static string CurrentArchitecture() =>
        RuntimeInformation.ProcessArchitecture switch
        {
            Architecture.X64 => "x64",
            Architecture.Arm64 => "arm64",
            Architecture.Arm => "arm",
            _ => "x86"
        };

    // ----- Installation par paquet système (Linux) -----

    /// <summary>
    /// Tente <c>snap</c> puis <c>apt</c> (paquet « bw ») si l'outil est présent ;
    /// élévation avec <c>sudo -n</c> uniquement (jamais d'invite bloquante).
    /// Retourne le chemin de la CLI installée, ou null pour passer au téléchargement.
    /// </summary>
    private async Task<string?> TryInstallFromPackagesAsync(
        IProgress<string>? progress, List<string> steps, CancellationToken ct)
    {
        (string Tool, string[] Arguments)[] attempts =
        [
            ("snap", ["snap", "install", "bw"]),
            ("apt-get", ["apt-get", "install", "-y", "bw"])
        ];

        foreach ((string tool, string[] arguments) in attempts)
        {
            if (FindCommandOnPath(tool) == null) continue;

            progress?.Report($"Installation du paquet « bw » via « {tool} »…");
            (int code, string stderr) = await RunCommandAsync(tool, arguments, ct).ConfigureAwait(false);
            if (code != 0)
            {
                // Élévation non interactive : si un mot de passe est requis, on
                // renonce proprement et on passe à la méthode suivante.
                (code, stderr) = await RunCommandAsync("sudo", ["-n", .. arguments], ct).ConfigureAwait(false);
            }

            if (code == 0)
            {
                steps.Add($"Paquet « bw » installé via « {tool} ».");
                string? found = BitwardenVaultService.DetectCliPath();
                if (found != null) return found;
                steps.Add("« bw » installé via le paquet mais introuvable dans le PATH — méthode suivante.");
            }
            else
            {
                string detail = FirstLine(stderr);
                steps.Add($"« {tool} » n'a pas pu installer « bw »{(detail.Length > 0 ? $" ({detail})" : "")} — méthode suivante.");
            }
        }
        return null;
    }

    // ----- Découverte de la release officielle -----

    /// <summary>Release officielle <c>cli-v…</c> et ses assets (nom + URL de téléchargement).</summary>
    private sealed record CliRelease(string Version, IReadOnlyList<CliAsset> Assets);

    /// <summary>Asset de release GitHub.</summary>
    private sealed record CliAsset(string Name, string Url);

    private static async Task<CliRelease> GetLatestCliReleaseAsync(CancellationToken ct)
    {
        EnsureOfficialSource(ReleasesApiUrl);
        using HttpClient http = CreateHttpClient();
        using HttpResponseMessage response = await http.GetAsync(ReleasesApiUrl, ct).ConfigureAwait(false);
        response.EnsureSuccessStatusCode();
        string json = await response.Content.ReadAsStringAsync(ct).ConfigureAwait(false);

        if (JToken.Parse(json) is not JArray releases)
            throw new InvalidOperationException("Réponse illisible de l'API GitHub des releases.");

        foreach (JToken token in releases)
        {
            string tag = (string?)token["tag_name"] ?? string.Empty;
            if (!tag.StartsWith("cli-v", StringComparison.Ordinal)) continue;

            List<CliAsset> assets = [];
            if (token["assets"] is JArray assetArray)
            {
                foreach (JToken asset in assetArray)
                {
                    string name = (string?)asset["name"] ?? string.Empty;
                    string url = (string?)asset["browser_download_url"] ?? string.Empty;
                    if (name.Length > 0 && url.Length > 0) assets.Add(new CliAsset(name, url));
                }
            }
            if (assets.Count > 0) return new CliRelease(tag["cli-v".Length..], assets);
        }

        throw new InvalidOperationException(
            "Aucune release « cli-v » trouvée sur github.com/bitwarden/clients — réessayez plus tard.");
    }

    /// <summary>
    /// Somme SHA-256 publiée pour <paramref name="assetName"/> (null si la release
    /// n'en publie pas — la vérification est alors simplement ignorée).
    /// </summary>
    private static async Task<string?> GetPublishedChecksumAsync(
        CliRelease release, string assetName, CancellationToken ct)
    {
        CliAsset? checksumAsset = release.Assets
            .FirstOrDefault(a => a.Name.Contains("sha256", StringComparison.OrdinalIgnoreCase));
        if (checksumAsset == null) return null;

        EnsureOfficialSource(checksumAsset.Url);
        using HttpClient http = CreateHttpClient();
        string content = await http.GetStringAsync(checksumAsset.Url, ct).ConfigureAwait(false);
        return ParsePublishedChecksum(content, assetName);
    }

    // ----- Téléchargement, vérification, extraction -----

    private static async Task DownloadFileAsync(string url, string destination, CancellationToken ct)
    {
        EnsureOfficialSource(url);
        using HttpClient http = CreateHttpClient();
        using HttpResponseMessage response = await http
            .GetAsync(url, HttpCompletionOption.ResponseHeadersRead, ct)
            .ConfigureAwait(false);
        response.EnsureSuccessStatusCode();

        await using FileStream file = new(destination, FileMode.Create, FileAccess.Write, FileShare.None);
        await response.Content.CopyToAsync(file, ct).ConfigureAwait(false);
    }

    private static async Task<string> ComputeSha256Async(string path, CancellationToken ct)
    {
        await using FileStream file = new(path, FileMode.Open, FileAccess.Read, FileShare.Read);
        using SHA256 sha = SHA256.Create();
        byte[] hash = await sha.ComputeHashAsync(file, ct).ConfigureAwait(false);
        return Convert.ToHexString(hash).ToLowerInvariant();
    }

    /// <summary>
    /// Extrait l'archive officielle et installe l'exécutable <c>bw</c> (avec ses
    /// fichiers voisins éventuels) dans le répertoire d'installation.
    /// </summary>
    private static string ExtractExecutable(string zipPath, string platform, List<string> steps)
    {
        string installDir = InstallDirectory(platform, LocalAppDataDirectory(), UserHomeDirectory());
        Directory.CreateDirectory(installDir);

        string staging = Path.Combine(Path.GetTempPath(), "moskito-bw-extract-" + Guid.NewGuid().ToString("N"));
        try
        {
            ZipFile.ExtractToDirectory(zipPath, staging);

            string executableName = ExecutableName(platform);
            string? source = Directory.EnumerateFiles(staging, executableName, SearchOption.AllDirectories)
                .FirstOrDefault();
            if (source == null)
                throw new InvalidOperationException($"L'archive ne contient pas d'exécutable « {executableName} ».");

            // L'exécutable et ses fichiers voisins (bibliothèques éventuelles) sont
            // installés ensemble ; le reste de l'archive est ignoré.
            string sourceDir = Path.GetDirectoryName(source)!;
            foreach (string file in Directory.EnumerateFiles(sourceDir))
                File.Copy(file, Path.Combine(installDir, Path.GetFileName(file)), overwrite: true);

            string installed = Path.Combine(installDir, executableName);
            if (!OperatingSystem.IsWindows())
            {
                File.SetUnixFileMode(installed,
                    UnixFileMode.UserRead | UnixFileMode.UserWrite | UnixFileMode.UserExecute |
                    UnixFileMode.GroupRead | UnixFileMode.GroupExecute |
                    UnixFileMode.OtherRead | UnixFileMode.OtherExecute);
            }

            steps.Add("Exécutable installé : " + PathDisplay.Shorten(installed));
            return installed;
        }
        finally
        {
            try { Directory.Delete(staging, recursive: true); } catch { /* fichier temporaire */ }
        }
    }

    /// <summary>
    /// Rend l'installation visible : PATH utilisateur persistant sous Windows
    /// (effet immédiat pour le processus courant), simple conseil PATH ailleurs
    /// (la détection Moskito sait déjà regarder ~/.local/bin).
    /// </summary>
    private static void EnsureOnPath(string installDir, string platform, List<string> steps)
    {
        if (platform == "windows" && OperatingSystem.IsWindows())
        {
            string userPath = Environment.GetEnvironmentVariable("PATH", EnvironmentVariableTarget.User) ?? string.Empty;
            bool present = userPath.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries)
                .Any(dir => string.Equals(dir.Trim(), installDir, StringComparison.OrdinalIgnoreCase));
            if (!present)
            {
                string updated = string.IsNullOrEmpty(userPath)
                    ? installDir
                    : installDir + Path.PathSeparator + userPath;
                Environment.SetEnvironmentVariable("PATH", updated, EnvironmentVariableTarget.User);
                steps.Add("Répertoire ajouté au PATH utilisateur : " + PathDisplay.Shorten(installDir) +
                          " (redémarrage des autres applications requis).");
            }

            // Effet immédiat dans le processus courant (détection sans redémarrage).
            string processPath = Environment.GetEnvironmentVariable("PATH") ?? string.Empty;
            Environment.SetEnvironmentVariable("PATH", installDir + Path.PathSeparator + processPath);
        }
        else if (!IsOnCurrentPath(installDir))
        {
            steps.Add("Ajoutez ce dossier au PATH : export PATH=\"" + PathDisplay.Shorten(installDir) +
                      ":$PATH\" (à placer dans la configuration de votre shell).");
        }
    }

    // ----- Petits utilitaires -----

    private static HttpClient CreateHttpClient()
    {
        HttpClient http = new() { Timeout = TimeSpan.FromMinutes(5) };
        http.DefaultRequestHeaders.UserAgent.Add(new ProductInfoHeaderValue("Moskito", "1.0"));
        return http;
    }

    /// <summary>Exécute une commande système (sans fenêtre) et retourne (code, sortie d'erreur).</summary>
    private static async Task<(int ExitCode, string StdErr)> RunCommandAsync(
        string fileName, IReadOnlyList<string> args, CancellationToken ct)
    {
        try
        {
            ProcessStartInfo startInfo = new()
            {
                FileName = fileName,
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true
            };
            foreach (string arg in args) startInfo.ArgumentList.Add(arg);

            using Process process = new() { StartInfo = startInfo };
            process.Start();
            Task<string> stdoutTask = process.StandardOutput.ReadToEndAsync(ct);
            Task<string> stderrTask = process.StandardError.ReadToEndAsync(ct);
            await process.WaitForExitAsync(ct).ConfigureAwait(false);
            _ = await stdoutTask.ConfigureAwait(false);
            return (process.ExitCode, await stderrTask.ConfigureAwait(false));
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (Exception ex)
        {
            return (-1, ex.Message);
        }
    }

    /// <summary>Chemin complet d'une commande présente dans le PATH, sinon null.</summary>
    private static string? FindCommandOnPath(string command)
    {
        string? path = Environment.GetEnvironmentVariable("PATH");
        if (string.IsNullOrEmpty(path)) return null;

        foreach (string dir in path.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
        {
            foreach (string name in OperatingSystem.IsWindows()
                         ? new[] { command + ".cmd", command + ".exe", command }
                         : new[] { command })
            {
                string candidate = Path.Combine(dir.Trim(), name);
                if (!File.Exists(candidate)) continue;
                if (!OperatingSystem.IsWindows() &&
                    !File.GetUnixFileMode(candidate).HasFlag(UnixFileMode.UserExecute))
                    continue;
                return candidate;
            }
        }
        return null;
    }

    private static bool IsOnCurrentPath(string directory)
    {
        string? path = Environment.GetEnvironmentVariable("PATH");
        if (string.IsNullOrEmpty(path)) return false;
        return path.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries)
            .Any(dir => string.Equals(dir.Trim(), directory, StringComparison.OrdinalIgnoreCase));
    }

    private static string LocalAppDataDirectory() =>
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);

    private static string UserHomeDirectory() =>
        Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);

    private static bool IsSha256Hex(string value) =>
        value.Length == 64 && value.All(Uri.IsHexDigit);

    private static string FirstLine(string text)
    {
        foreach (string line in (text ?? string.Empty).Split('\n'))
        {
            string trimmed = line.Trim();
            if (trimmed.Length > 0) return trimmed;
        }
        return string.Empty;
    }
}
