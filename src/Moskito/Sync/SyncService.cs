using Moskito.ViewModels;

namespace Moskito.Sync;

/// <summary>
/// Façade de synchronisation de l'application : construit et pilote le moteur
/// (<see cref="SyncEngine"/>) à partir des options et des fichiers suivis —
/// `connections.xml` (connexions), `vault.enc` (coffre), `options.json` (options).
/// Offline-first : les fichiers locaux font foi, la synchro tourne en tâche de
/// fond et reprend dès que le réseau revient.
///
/// Trois modes (voir <see cref="Mode"/>, modifiables à tout moment sans perte
/// de données — chaque transport conserve sa propre mémoire de versions) :
/// - <see cref="SyncMode.Off"/> : aucune synchronisation ;
/// - <see cref="SyncMode.Server"/> : serveur Moskito (<c>src/Moskito.SyncServer</c>) ;
/// - <see cref="SyncMode.Folder"/> : simple dossier partagé (Google Drive,
///   Nextcloud, Syncthing, SMB…) où sont déposés les mêmes blobs chiffrés —
///   aucun serveur, la réplication passe par le client de fichiers du système.
///
/// Secret de synchro (jamais persisté sur le disque) — règle documentée :
/// 1. si un coffre existe, le mot de passe maître du coffre (passé par
///    <see cref="SetMasterPassword"/> au déverrouillage) ;
/// 2. sinon, une phrase secrète de synchro dédiée (<see cref="SetSecret"/>),
///    saisie dans Paramètres → Synchro ;
/// 3. sans secret, aucune donnée n'est synchronisée (le distant ne reçoit que
///    du chiffré, jamais en clair).
/// </summary>
public sealed class SyncService
{
    private static SyncService? _instance;

    /// <summary>Instance unique (l'UI et le démarrage de l'application la partagent).</summary>
    public static SyncService Instance => _instance ??= new SyncService();

    private SyncEngine? _engine;
    private string _secret = string.Empty;
    private string? _configSignature;

    /// <summary>État courant (statut, dernière synchro, conflits).</summary>
    public SyncStateInfo Current => _engine?.Current ?? SyncStateInfo.Initial;

    /// <summary>Vrai si le moteur de fond tourne (synchro activée et distant configuré).</summary>
    public bool IsRunning => _engine != null;

    /// <summary>
    /// Mode de synchronisation courant (Off | Server | Folder). L'écriture ne
    /// fait que modifier les options : appeler <see cref="ApplyOptions"/> (puis
    /// sauver les options) pour prendre effet. Aucune donnée n'est perdue au
    /// changement de mode.
    /// </summary>
    public SyncMode Mode
    {
        get => AppOptions.Current.EffectiveSyncMode;
        set => AppOptions.Current.SyncMode = value;
    }

    /// <summary>
    /// Dossier partagé du mode <see cref="SyncMode.Folder"/> (Google Drive,
    /// Nextcloud, Syncthing, SMB…). Même contrat que <see cref="Mode"/>.
    /// </summary>
    public string FolderPath
    {
        get => AppOptions.Current.SyncFolder;
        set => AppOptions.Current.SyncFolder = value ?? string.Empty;
    }

    /// <summary>Chaque changement d'état est republié par la façade.</summary>
    public event EventHandler<SyncStateInfo>? StateChanged;

    /// <summary>Émis quand un fichier distant vient d'être appliqué localement.</summary>
    public event EventHandler<SyncFileAppliedEventArgs>? FileApplied;

    /// <summary>
    /// Démarre le moteur selon les options courantes, ou le reconfigure si le
    /// mode / l'URL / le jeton / le dossier / l'activation ont changé.
    /// Idempotent. Fonctionnel pour les trois modes.
    /// </summary>
    public void ApplyOptions()
    {
        AppOptions options = AppOptions.Current;
        SyncMode mode = options.EffectiveSyncMode;
        string signature = $"{mode}|{options.SyncServerUrl}|{options.SyncToken}|{options.SyncFolder}";

        if (_engine != null && _configSignature == signature) return;

        // Transport selon le mode — null = désactivé ou non configuré.
        ISyncTransport? transport = CreateTransport(options);
        if (transport == null)
        {
            // Désactivé ou non configuré : on arrête proprement un éventuel moteur.
            SyncEngine? previous = _engine;
            _engine = null;
            _configSignature = null;
            if (previous != null)
            {
                previous.StateChanged -= OnEngineStateChanged;
                previous.FileApplied -= OnEngineFileApplied;
                _ = previous.DisposeAsync().AsTask();
            }

            return;
        }

        // Construction (ou reconstruction) du moteur avec les fichiers de l'application.
        string directory = Path.GetDirectoryName(AppOptions.OptionsPath)!;
        SyncEngine engine = new(
            [
                new SyncBlobSpec("connections", MainViewModel.ConnectionsFilePath),
                new SyncBlobSpec("vault", Security.VaultService.VaultPath),
                new SyncBlobSpec("options", AppOptions.OptionsPath)
            ],
            transport,
            Path.Combine(directory, "sync-state.json"));

        if (_secret.Length > 0) engine.SetSecret(_secret);

        SyncEngine? previousEngine = _engine;
        _engine = engine;
        _configSignature = signature;
        engine.StateChanged += OnEngineStateChanged;
        engine.FileApplied += OnEngineFileApplied;
        engine.Start();

        if (previousEngine != null)
        {
            previousEngine.StateChanged -= OnEngineStateChanged;
            previousEngine.FileApplied -= OnEngineFileApplied;
            _ = previousEngine.DisposeAsync().AsTask();
        }
    }

    /// <summary>
    /// Construit le transport du mode courant, ou null si le mode est
    /// <see cref="SyncMode.Off"/> ou mal configuré (URL absente/invalide,
    /// dossier absent). Une configuration invalide arrête la synchro sans
    /// jamais lever d'erreur dans l'UI.
    /// </summary>
    private static ISyncTransport? CreateTransport(AppOptions options)
    {
        try
        {
            return options.EffectiveSyncMode switch
            {
                SyncMode.Server when !string.IsNullOrWhiteSpace(options.SyncServerUrl) =>
                    new SyncHttpClient(new Uri(options.SyncServerUrl), options.SyncToken),
                SyncMode.Folder when !string.IsNullOrWhiteSpace(options.SyncFolder) =>
                    new FolderSyncTransport(options.SyncFolder),
                _ => null
            };
        }
        catch (Exception ex) when (ex is UriFormatException or ArgumentException or NotSupportedException)
        {
            return null;
        }
    }

    /// <summary>Alias lisible pour le démarrage initial (appelé par l'accroche de démarrage).</summary>
    public void Start() => ApplyOptions();

    /// <summary>
    /// Définit le secret de synchro (phrase dédiée saisie dans les Paramètres).
    /// Conservé en mémoire uniquement, jamais écrit sur le disque.
    /// </summary>
    public void SetSecret(string secret)
    {
        _secret = secret ?? string.Empty;
        _engine?.SetSecret(_secret);
    }

    /// <summary>
    /// Point d'accroche « coffre » : à appeler au déverrouillage du coffre avec le
    /// mot de passe maître (qui devient le secret de synchro — même secret sur
    /// toutes les machines).
    /// </summary>
    public void SetMasterPassword(string masterPassword) => SetSecret(masterPassword);

    /// <summary>Efface le secret de mémoire (verrouillage du coffre, fermeture).</summary>
    public void ClearSecret()
    {
        _secret = string.Empty;
        _engine?.ClearSecret();
    }

    /// <summary>Force un passage de synchronisation (bouton « Synchroniser maintenant »).</summary>
    public Task SyncNowAsync()
    {
        ApplyOptions();
        return _engine?.SyncNowAsync() ?? Task.CompletedTask;
    }

    /// <summary>Applique l'état distant en local (bouton « Importer l'état distant »).</summary>
    public Task ImportRemoteAsync()
    {
        ApplyOptions();
        return _engine?.ImportRemoteAsync() ?? Task.CompletedTask;
    }

    /// <summary>Arrêt propre du moteur de fond.</summary>
    public Task StopAsync()
    {
        SyncEngine? engine = _engine;
        _engine = null;
        _configSignature = null;
        return engine?.DisposeAsync().AsTask() ?? Task.CompletedTask;
    }

    private void OnEngineStateChanged(object? sender, SyncStateInfo e) => StateChanged?.Invoke(this, e);
    private void OnEngineFileApplied(object? sender, SyncFileAppliedEventArgs e) => FileApplied?.Invoke(this, e);
}
