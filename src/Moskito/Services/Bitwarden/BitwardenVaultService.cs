namespace Moskito.Services.Bitwarden;

/// <summary>
/// Accès au coffre d'identifiants Bitwarden/Vaultwarden via la CLI officielle
/// <c>bw</c> : détection de la CLI, état du coffre, déverrouillage (jeton de
/// session conservé <b>en mémoire uniquement</b>, jamais sur disque), liste et
/// détail des items, synchronisation et résolution de références
/// <c>bw:&lt;id-ou-nom&gt;</c>.
/// Gère aussi la configuration du serveur (Vaultwarden/Bitwarden auto-hébergé),
/// le test de connexion structuré et l'installation automatique des pré-requis.
/// Toutes les opérations sont asynchrones (aucun blocage de l'interface) et
/// lèvent <see cref="BitwardenVaultException"/> avec un message en français.
/// L'exécution de la CLI, le sondage serveur, l'installation et la persistance
/// de configuration passent par des interfaces injectables (testables).
/// </summary>
public sealed class BitwardenVaultService : IBitwardenVaultSource
{
    /// <summary>Variable d'environnement qui force le chemin de la CLI <c>bw</c>.</summary>
    public const string PathOverrideVariable = "MOSKITO_BW_PATH";

    /// <summary>
    /// Message d'aide affiché quand la CLI est absente (lien d'installation officiel).
    /// </summary>
    public const string InstallHint =
        "Installez la CLI officielle Bitwarden (https://bitwarden.com/help/cli/) " +
        "ou définissez la variable d'environnement MOSKITO_BW_PATH avec le chemin de « bw ».";

    /// <summary>Serveur par défaut (Bitwarden cloud) utilisé pour réinitialiser la configuration.</summary>
    public const string DefaultServerUrl = "https://api.bitwarden.com";

    /// <summary>
    /// Variable d'environnement éphémère du processus enfant portant le mot de
    /// passe maître pour <c>bw unlock --passwordenv</c> : le mot de passe ne
    /// passe ni en ligne de commande (visible dans « ps »), ni sur disque.
    /// </summary>
    private const string PasswordEnvVar = "MOSKITO_BW_MASTER";

    /// <summary>Clé de session ambiante éventuellement fournie par l'utilisateur.</summary>
    private const string AmbientSessionVar = "BW_SESSION";

    private readonly IBitwardenCliRunner _runner;
    private readonly IBitwardenServerProbe _probe;
    private readonly IBitwardenCliInstaller _installer;
    private readonly IBitwardenConfigStore _configStore;
    private readonly Func<string?>? _cliLocator;   // anicroche de test (détection)

    private string? _cliPath;        // cache de la détection
    private string? _sessionToken;   // jeton bw unlock : mémoire uniquement

    /// <summary>
    /// Crée le service. Sans paramètre, utilise la CLI réelle (processus), le
    /// sondage HTTP, l'installateur officiel et la persistance dans les options.
    /// Les doubles injectés servent aux tests unitaires.
    /// </summary>
    public BitwardenVaultService(
        IBitwardenCliRunner? runner = null,
        IBitwardenServerProbe? probe = null,
        IBitwardenCliInstaller? installer = null,
        IBitwardenConfigStore? configStore = null,
        Func<string?>? cliLocator = null)
    {
        _runner = runner ?? new ProcessBitwardenCliRunner();
        _probe = probe ?? new HttpBitwardenServerProbe();
        _installer = installer ?? new GitHubBitwardenCliInstaller();
        _configStore = configStore ?? new AppOptionsBitwardenConfigStore();
        _cliLocator = cliLocator;
    }

    /// <summary>
    /// Chemin de la CLI détectée, ou null si elle est absente. En test, la
    /// détection peut être remplacée par la fonction injectée au constructeur.
    /// </summary>
    public string? CliPath => _cliLocator != null ? _cliLocator() : _cliPath ??= DetectCliPath();

    /// <summary>Vrai si la CLI <c>bw</c> a été trouvée.</summary>
    public bool IsInstalled => CliPath != null;

    /// <summary>Vrai si ce service détient un jeton de session (coffre déverrouillé).</summary>
    public bool IsUnlocked => _sessionToken != null;

    /// <summary>Dernier état connu du coffre (rafraîchi par <see cref="GetStatusAsync"/>).</summary>
    public BitwardenVaultState State { get; private set; } = BitwardenVaultState.NotInstalled;

    /// <summary>
    /// Recherche la CLI <c>bw</c> : surcharge <c>MOSKITO_BW_PATH</c> d'abord, puis
    /// le PATH, puis les emplacements courants d'installation. Si la surcharge est
    /// définie mais pointe sur un fichier absent, elle est ignorée et la recherche
    /// standard reprend.
    /// </summary>
    public static string? DetectCliPath()
    {
        string? over = Environment.GetEnvironmentVariable(PathOverrideVariable);
        if (!string.IsNullOrWhiteSpace(over))
        {
            string expanded = ExpandHome(over.Trim());
            if (File.Exists(expanded)) return expanded;
        }

        foreach (string dir in PathDirectories())
        {
            string? hit = FirstExecutable(dir);
            if (hit != null) return hit;
        }

        foreach (string dir in CommonDirectories())
        {
            string? hit = FirstExecutable(dir);
            if (hit != null) return hit;
        }

        return null;
    }

    /// <summary>Oublie le résultat de la détection (à appeler après installation de la CLI).</summary>
    public void RedetectCli() => _cliPath = null;

    /// <summary>
    /// Interroge l'état du coffre via <c>bw status</c>. Ne lève pas d'exception si
    /// la CLI est absente : l'état vaut alors <see cref="BitwardenVaultState.NotInstalled"/>.
    /// </summary>
    public async Task<BitwardenVaultState> GetStatusAsync(CancellationToken ct = default) =>
        (await GetStatusInfoAsync(ct).ConfigureAwait(false)).State;

    /// <summary>
    /// Interroge l'état détaillé du coffre via <c>bw status</c> : état de la
    /// session, serveur configuré et compte connecté. Comme
    /// <see cref="GetStatusAsync"/>, l'état tient compte du jeton de session
    /// conservé en mémoire par ce service.
    /// </summary>
    public async Task<BitwardenStatusInfo> GetStatusInfoAsync(CancellationToken ct = default)
    {
        if (!IsInstalled)
        {
            State = BitwardenVaultState.NotInstalled;
            return new BitwardenStatusInfo(State, string.Empty, string.Empty, string.Empty, string.Empty);
        }

        string json = await RunBwAsync(["status", "--nointeraction"], null, ct).ConfigureAwait(false);
        BitwardenStatusInfo info = BitwardenOutputParser.ParseStatusDetails(json);

        // bw status reflète la variable d'environnement BW_SESSION : notre propre
        // jeton (en mémoire) peut rester valide même quand bw signale « locked ».
        State = info.State == BitwardenVaultState.Locked && _sessionToken != null
            ? BitwardenVaultState.Unlocked
            : info.State;
        return info with { State = State };
    }

    /// <summary>
    /// Déverrouille le coffre via <c>bw unlock --passwordenv … --raw</c> et retient
    /// le jeton de session en mémoire (jamais écrit sur disque).
    /// Lève <see cref="BitwardenVaultException"/> (InvalidMasterPassword) si le mot
    /// de passe maître est faux, (NotLoggedIn) si aucune session n'est ouverte.
    /// </summary>
    public async Task UnlockAsync(string masterPassword, CancellationToken ct = default)
    {
        if (string.IsNullOrEmpty(masterPassword))
            throw new BitwardenVaultException(
                "Le mot de passe maître ne peut pas être vide.",
                BitwardenErrorReason.InvalidMasterPassword);

        string token = await RunBwAsync(
            ["unlock", "--passwordenv", PasswordEnvVar, "--raw", "--nointeraction"],
            new Dictionary<string, string> { [PasswordEnvVar] = masterPassword },
            ct).ConfigureAwait(false);

        if (string.IsNullOrWhiteSpace(token))
            throw new BitwardenVaultException(
                "bw unlock n'a renvoyé aucun jeton de session.",
                BitwardenErrorReason.CommandFailed);

        _sessionToken = token;
        State = BitwardenVaultState.Unlocked;
    }

    /// <summary>
    /// Liste les items de connexion du coffre (<c>bw list items</c>), avec recherche
    /// optionnelle. Le nom des dossiers est résolu via <c>bw list folders</c>
    /// (tolérant aux pannes : sans dossier, la colonne reste vide).
    /// </summary>
    public async Task<IReadOnlyList<BitwardenListItem>> ListItemsAsync(
        string? search = null,
        CancellationToken ct = default)
    {
        List<string> args = ["list", "items", "--nointeraction"];
        args.AddRange(SessionArgs());
        if (!string.IsNullOrWhiteSpace(search))
        {
            args.Add("--search");
            args.Add(search.Trim());
        }

        string json = await RunBwAsync(args, null, ct).ConfigureAwait(false);

        IReadOnlyDictionary<string, string> folders;
        try
        {
            List<string> folderArgs = ["list", "folders", "--nointeraction"];
            folderArgs.AddRange(SessionArgs());
            string foldersJson = await RunBwAsync(folderArgs, null, ct).ConfigureAwait(false);
            folders = BitwardenOutputParser.ParseFolders(foldersJson);
        }
        catch (BitwardenVaultException)
        {
            folders = new Dictionary<string, string>();   // libellés de dossier facultatifs
        }

        return BitwardenOutputParser.ParseItems(json, folders);
    }

    /// <summary>
    /// Récupère le détail d'un item via <c>bw get item &lt;id-ou-nom&gt;</c> :
    /// identifiant, mot de passe, domaine (champ « domain »), URI et TOTP.
    /// Lève ItemNotFound ou AmbiguousItem selon la recherche.
    /// </summary>
    public async Task<BitwardenItemDetail> GetItemAsync(string idOrName, CancellationToken ct = default)
    {
        if (string.IsNullOrWhiteSpace(idOrName))
            throw new BitwardenVaultException(
                "Identifiant d'item vide.",
                BitwardenErrorReason.ItemNotFound);

        List<string> args = ["get", "item", idOrName.Trim(), "--nointeraction"];
        args.AddRange(SessionArgs());

        string json = await RunBwAsync(args, null, ct).ConfigureAwait(false);
        return BitwardenOutputParser.ParseItem(json);
    }

    /// <summary>Rafraîchit la copie locale du coffre distant (<c>bw sync</c>).</summary>
    public async Task SyncAsync(CancellationToken ct = default)
    {
        List<string> args = ["sync", "--nointeraction"];
        args.AddRange(SessionArgs());
        await RunBwAsync(args, null, ct).ConfigureAwait(false);
    }

    /// <summary>
    /// Résout une référence <c>bw:&lt;id-ou-nom&gt;</c> en identifiant prêt à
    /// remplir (utilisateur, mot de passe, domaine) avec la référence
    /// <c>bw:&lt;id&gt;</c> à stocker dans <c>MoskitoCredential</c>.
    /// Retourne null si <paramref name="reference"/> n'est pas une référence
    /// <c>bw:</c> ; lève la bonne exception si l'item est absent ou ambigu.
    /// </summary>
    public async Task<BitwardenCredential?> ResolveAsync(string reference, CancellationToken ct = default)
    {
        if (!BitwardenReference.TryParse(reference, out string target)) return null;

        BitwardenItemDetail detail;
        if (BitwardenReference.LooksLikeItemId(target))
        {
            detail = await GetItemAsync(target, ct).ConfigureAwait(false);
        }
        else
        {
            IReadOnlyList<BitwardenListItem> candidates = await ListItemsAsync(target, ct).ConfigureAwait(false);
            BitwardenListItem pick = BitwardenReference.SelectByName(candidates, target);
            detail = await GetItemAsync(pick.Id, ct).ConfigureAwait(false);
        }

        return new BitwardenCredential(
            detail.Username,
            detail.Password,
            detail.Domain,
            BitwardenReference.Format(detail.Id),
            detail.Name);
    }

    /// <summary>
    /// Oublie le jeton de session en mémoire (verrouillage local). Le coffre
    /// distant reste connecté : seul le jeton de ce service est détruit.
    /// </summary>
    public void Lock()
    {
        _sessionToken = null;
        if (State == BitwardenVaultState.Unlocked)
            State = BitwardenVaultState.Locked;
    }

    // ----- Configuration du serveur (Vaultwarden/Bitwarden auto-hébergé) -----

    /// <summary>
    /// Normalise et valide une URL de serveur : espaces retirés, schéma
    /// <c>https://</c> ajouté si absent. Lève
    /// <see cref="BitwardenVaultException"/> (InvalidServerUrl) pour toute valeur
    /// qui n'est pas une adresse http(s) exploitable.
    /// </summary>
    public static string NormalizeServerUrl(string url)
    {
        string trimmed = (url ?? string.Empty).Trim();
        if (trimmed.Length == 0)
            throw new BitwardenVaultException(
                "L'URL du serveur ne peut pas être vide — attendu une adresse telle que " +
                "https://vault.demo.example (ou utilisez la réinitialisation vers Bitwarden cloud).",
                BitwardenErrorReason.InvalidServerUrl);

        // Sans schéma explicite, https:// est supposé (usage courant : « vault.demo.example »).
        string candidate = trimmed.Contains("://", StringComparison.Ordinal) ? trimmed : "https://" + trimmed;

        if (!Uri.TryCreate(candidate, UriKind.Absolute, out Uri? uri)
            || (uri.Scheme != Uri.UriSchemeHttp && uri.Scheme != Uri.UriSchemeHttps)
            || string.IsNullOrEmpty(uri.Host))
        {
            throw new BitwardenVaultException(
                $"URL de serveur invalide : « {trimmed} » — attendu une adresse http(s) telle que " +
                "https://vault.demo.example.",
                BitwardenErrorReason.InvalidServerUrl);
        }

        return candidate;
    }

    /// <summary>
    /// Configure le serveur du coffre tierce (<c>bw config server &lt;url&gt;</c>)
    /// et mémorise l'URL dans les options (<c>BwServerUrl</c>) pour la retrouver
    /// au démarrage. Retourne l'URL normalisée. Lève InvalidServerUrl pour une
    /// URL invalide, CliNotFound si la CLI est absente (installez d'abord les
    /// pré-requis via <see cref="EnsureCliInstalledAsync"/>).
    /// </summary>
    public async Task<string> SetServerAsync(string url, CancellationToken ct = default)
    {
        string normalized = NormalizeServerUrl(url);
        await RunBwAsync(["config", "server", normalized], null, ct).ConfigureAwait(false);
        _configStore.SetServerUrl(normalized);
        return normalized;
    }

    /// <summary>
    /// Réinitialise la configuration serveur vers Bitwarden cloud
    /// (<see cref="DefaultServerUrl"/>) et efface l'URL mémorisée dans les options.
    /// </summary>
    public async Task ResetServerAsync(CancellationToken ct = default)
    {
        await RunBwAsync(["config", "server", DefaultServerUrl], null, ct).ConfigureAwait(false);
        _configStore.SetServerUrl(null);
    }

    /// <summary>
    /// URL du serveur effectivement configurée (chaîne vide = Bitwarden cloud par
    /// défaut). La CLI fait foi (<c>bw status</c>) ; si elle est absente ou
    /// illisible, la dernière valeur mémorisée dans les options est renvoyée.
    /// </summary>
    public async Task<string> GetServerAsync(CancellationToken ct = default)
    {
        string? stored = _configStore.GetServerUrl();
        if (!IsInstalled) return stored ?? string.Empty;

        BitwardenStatusInfo info = await GetStatusInfoAsync(ct).ConfigureAwait(false);
        return info.ServerUrl.Length > 0 ? info.ServerUrl : stored ?? string.Empty;
    }

    // ----- Test de connexion -----

    /// <summary>
    /// Test de connexion structuré, sans exception : CLI présente ? version ?
    /// serveur atteignable ? session ouverte/verrouillée ? compte connecté ?
    /// Chaque constat est expliqué en français dans <see cref="BitwardenConnectionReport.Messages"/>
    /// (prêt à afficher côté UI). Seule l'annulation par l'utilisateur est propagée.
    /// </summary>
    public async Task<BitwardenConnectionReport> TestConnectionAsync(CancellationToken ct = default)
    {
        List<string> messages = [];
        string? cli = CliPath;

        if (cli == null)
        {
            messages.Add("CLI bw introuvable — installez les pré-requis (installation automatique) ou " + InstallHint);
            return new BitwardenConnectionReport(
                false, null, null, _configStore.GetServerUrl() ?? string.Empty,
                null, BitwardenVaultState.NotInstalled, null, messages);
        }

        // 1. Version de la CLI.
        string? version = null;
        try
        {
            version = (await RunBwAsync(["--version"], null, ct).ConfigureAwait(false)).Trim();
            messages.Add($"CLI bw détectée (version {version}) : {PathDisplay.Shorten(cli)}.");
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (BitwardenVaultException ex)
        {
            messages.Add("La CLI bw est présente mais n'a pas pu être interrogée : " + ex.Message);
        }

        // 2. État du coffre, serveur configuré et compte connecté.
        BitwardenVaultState? state = null;
        string serverUrl = _configStore.GetServerUrl() ?? string.Empty;
        string? accountEmail = null;
        try
        {
            BitwardenStatusInfo info = await GetStatusInfoAsync(ct).ConfigureAwait(false);
            state = info.State;
            serverUrl = info.ServerUrl.Length > 0 ? info.ServerUrl : serverUrl;
            accountEmail = info.UserEmail.Length > 0 ? info.UserEmail : null;
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (BitwardenVaultException ex)
        {
            messages.Add("État du coffre non déterminé : " + ex.Message);
        }

        // 3. Atteignabilité du serveur (testée seulement si un serveur est configuré).
        bool? reachable = null;
        if (serverUrl.Length > 0)
        {
            try
            {
                reachable = await _probe.IsReachableAsync(serverUrl, ct).ConfigureAwait(false);
                messages.Add(reachable == true
                    ? $"Serveur joignable : {serverUrl}."
                    : $"Serveur injoignable : {serverUrl} — vérifiez l'URL, le pare-feu et le réseau.");
            }
            catch (OperationCanceledException)
            {
                throw;
            }
            catch (Exception ex)
            {
                messages.Add("Test d'atteignabilité du serveur impossible : " + ex.Message);
            }
        }
        else
        {
            messages.Add("Aucun serveur personnalisé configuré (Bitwarden cloud par défaut) — atteignabilité non testée.");
        }

        // 4. Synthèse en français, prête à afficher.
        switch (state)
        {
            case BitwardenVaultState.Unlocked:
                messages.Add(accountEmail != null
                    ? $"Compte connecté : {accountEmail} — coffre déverrouillé, prêt à l'emploi."
                    : "Compte connecté — coffre déverrouillé, prêt à l'emploi.");
                break;
            case BitwardenVaultState.Locked:
                messages.Add("Session ouverte mais coffre verrouillé — déverrouillez-le avec le mot de passe maître.");
                break;
            case BitwardenVaultState.NotLoggedIn:
                messages.Add("Aucun compte connecté — ouvrez une session avec « bw login ».");
                break;
            case BitwardenVaultState.NotInstalled:
                break;   // déjà signalé en tête de rapport
            default:
                messages.Add("État du coffre non déterminé — réessayez après l'installation des pré-requis.");
                break;
        }

        return new BitwardenConnectionReport(
            true, cli, version, serverUrl, reachable, state, accountEmail, messages);
    }

    // ----- Installation des pré-requis -----

    /// <summary>
    /// S'assure que la CLI <c>bw</c> est installée : détection d'abord, puis
    /// installation automatique (<see cref="IBitwardenCliInstaller"/>) si elle est
    /// absente. Retourne un rapport avec le chemin installé, la méthode retenue et
    /// chaque étape expliquée — ou des instructions manuelles claires en cas
    /// d'échec. Asynchrone, annulable, chaque étape est rapportée via
    /// <paramref name="progress"/> (aucun blocage de l'UI).
    /// </summary>
    public async Task<BitwardenInstallResult> EnsureCliInstalledAsync(
        IProgress<string>? progress = null,
        CancellationToken ct = default)
    {
        string? cli = CliPath;
        if (cli != null)
        {
            string message = "CLI bw déjà installée : " + PathDisplay.Shorten(cli);
            progress?.Report(message);
            return new BitwardenInstallResult(true, true, cli, "déjà installée", [message], []);
        }

        progress?.Report("La CLI bw est absente — installation automatique des pré-requis…");
        BitwardenInstallResult result = await _installer.InstallAsync(progress, ct).ConfigureAwait(false);

        // La détection repart de zéro : le PATH ou les emplacements courants ont pu changer.
        RedetectCli();
        string? installed = CliPath;
        ct.ThrowIfCancellationRequested();

        if (installed != null)
            return result with { Success = true, CliPath = installed };

        List<string> steps =
        [
            .. result.Steps,
            "La CLI installée n'est pas visible dans le PATH — redémarrez votre session ou " +
            "définissez MOSKITO_BW_PATH avec son chemin complet."
        ];
        IReadOnlyList<string> manual = result.ManualInstructions.Count > 0
            ? result.ManualInstructions
            : GitHubBitwardenCliInstaller.ManualInstructions();
        return result with { Success = false, CliPath = null, Steps = steps, ManualInstructions = manual };
    }

    /// <summary>
    /// Arguments de session pour une commande <c>bw</c> : le jeton en mémoire s'il
    /// existe, sinon la variable ambiante BW_SESSION, sinon une erreur Locked.
    /// </summary>
    private IReadOnlyList<string> SessionArgs()
    {
        if (!string.IsNullOrEmpty(_sessionToken))
            return ["--session", _sessionToken];

        if (!string.IsNullOrEmpty(Environment.GetEnvironmentVariable(AmbientSessionVar)))
            return [];   // la CLI utilise la variable d'environnement ambiante

        throw new BitwardenVaultException(
            State == BitwardenVaultState.NotLoggedIn
                ? "Aucune session n'est ouverte sur ce coffre — connectez-vous avec « bw login »."
                : "Le coffre Bitwarden est verrouillé — déverrouillez-le avec le mot de passe maître.",
            State == BitwardenVaultState.NotLoggedIn
                ? BitwardenErrorReason.NotLoggedIn
                : BitwardenErrorReason.Locked);
    }

    /// <summary>
    /// Exécute une commande <c>bw</c> et retourne sa sortie standard (UTF-8).
    /// Tout échec devient <see cref="BitwardenVaultException"/> avec un message
    /// français ; l'expiration du jeton efface celui en mémoire. L'exécution
    /// effective passe par <see cref="IBitwardenCliRunner"/> (simulable en test).
    /// </summary>
    private async Task<string> RunBwAsync(
        IReadOnlyList<string> args,
        IReadOnlyDictionary<string, string>? environment,
        CancellationToken ct)
    {
        string? cli = CliPath;
        if (cli == null)
            throw new BitwardenVaultException(
                "La CLI Bitwarden « bw » est introuvable. " + InstallHint,
                BitwardenErrorReason.CliNotFound);

        BitwardenCliResult result;
        try
        {
            result = await _runner.RunAsync(cli, args, environment, ct).ConfigureAwait(false);
        }
        catch (OperationCanceledException)
        {
            throw;
        }
        catch (BitwardenVaultException)
        {
            throw;
        }
        catch (Exception ex)
        {
            throw new BitwardenVaultException(
                $"Impossible de lancer la CLI bw ({ex.Message}). {InstallHint}",
                BitwardenErrorReason.CliNotFound,
                ex);
        }

        if (result.ExitCode != 0)
            throw MapError(result.StandardError, result.ExitCode);

        return result.StandardOutput.Trim();
    }

    /// <summary>
    /// Traduit un échec de la CLI (sortie d'erreur en anglais) en exception
    /// française typée — y compris l'expiration du jeton de session.
    /// </summary>
    private BitwardenVaultException MapError(string stderr, int exitCode)
    {
        string detail = stderr.Trim();
        string lower = detail.ToLowerInvariant();

        if (lower.Contains("not logged in") || lower.Contains("unauthenticated"))
        {
            State = BitwardenVaultState.NotLoggedIn;
            return new BitwardenVaultException(
                "Aucune session n'est ouverte sur ce coffre — connectez-vous avec « bw login ».",
                BitwardenErrorReason.NotLoggedIn);
        }

        if (lower.Contains("invalid master password"))
        {
            return new BitwardenVaultException(
                "Mot de passe maître incorrect.",
                BitwardenErrorReason.InvalidMasterPassword);
        }

        if ((lower.Contains("session") && (lower.Contains("invalid") || lower.Contains("expired")))
            || lower.Contains("vault is locked"))
        {
            _sessionToken = null;
            State = BitwardenVaultState.Locked;
            return new BitwardenVaultException(
                "Le jeton de session du coffre a expiré — déverrouillez à nouveau.",
                BitwardenErrorReason.SessionExpired);
        }

        if (lower.Contains("more than one result") || lower.Contains("multiple results"))
        {
            return new BitwardenVaultException(
                "Plusieurs items du coffre correspondent — précisez le nom exact ou utilisez « bw:<id> ».",
                BitwardenErrorReason.AmbiguousItem);
        }

        if (lower.Contains("could not find") || lower.Contains("not found") || lower.Contains("no result"))
        {
            return new BitwardenVaultException(
                "Aucun item du coffre ne correspond à cette référence.",
                BitwardenErrorReason.ItemNotFound);
        }

        string suffix = detail.Length > 0 ? $" — {detail}" : string.Empty;
        return new BitwardenVaultException(
            $"La commande bw a échoué (code {exitCode}){suffix}.",
            BitwardenErrorReason.CommandFailed);
    }

    /// <summary>Directories du PATH, dans l'ordre.</summary>
    private static IEnumerable<string> PathDirectories()
    {
        string? path = Environment.GetEnvironmentVariable("PATH");
        if (string.IsNullOrEmpty(path)) yield break;
        foreach (string dir in path.Split(Path.PathSeparator, StringSplitOptions.RemoveEmptyEntries))
            yield return dir.Trim();
    }

    /// <summary>Emplacements courants d'installation de la CLI <c>bw</c>.</summary>
    private static IEnumerable<string> CommonDirectories()
    {
        if (OperatingSystem.IsWindows())
        {
            yield return Environment.ExpandEnvironmentVariables(@"%APPDATA%\npm");
            yield return Environment.ExpandEnvironmentVariables(@"%LOCALAPPDATA%\npm");
            yield return Environment.ExpandEnvironmentVariables(@"%ProgramFiles%\nodejs");
            // Répertoire d'installation de l'installateur automatique de Moskito.
            yield return Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
                "Moskito", "bin");
        }
        else
        {
            yield return "/usr/bin";
            yield return "/usr/local/bin";
            yield return "/bin";
            yield return "/snap/bin";
            yield return "/opt/homebrew/bin";
            yield return Path.Combine(UserHome(), ".local", "bin");
            yield return Path.Combine(UserHome(), ".npm-global", "bin");
        }
    }

    /// <summary>Noms d'exécutable possibles selon la plateforme.</summary>
    private static IEnumerable<string> CandidateNames() =>
        OperatingSystem.IsWindows() ? ["bw.cmd", "bw.exe", "bw"] : ["bw"];

    /// <summary>Premier exécutable <c>bw</c> présent dans un répertoire, sinon null.</summary>
    private static string? FirstExecutable(string directory)
    {
        if (string.IsNullOrWhiteSpace(directory)) return null;
        foreach (string name in CandidateNames())
        {
            string candidate = Path.Combine(ExpandHome(directory), name);
            if (!File.Exists(candidate)) continue;
            // Sous Unix, un fichier non exécutable n'est pas une CLI exploitable.
            if (!OperatingSystem.IsWindows() &&
                !File.GetUnixFileMode(candidate).HasFlag(UnixFileMode.UserExecute))
                continue;
            return candidate;
        }
        return null;
    }

    /// <summary>Déplie « ~ » en répertoire utilisateur.</summary>
    private static string ExpandHome(string path) =>
        path.StartsWith('~')
            ? Path.Combine(UserHome(), path[1..].TrimStart('/', '\\'))
            : path;

    private static string UserHome() =>
        Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
}
