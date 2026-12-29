using System.Net.Http;

namespace Moskito.Sync;

/// <summary>Options d'exécution du moteur (intervalles réglables pour les tests).</summary>
public sealed class SyncEngineOptions
{
    /// <summary>Périodicité du pull des versions distantes (~5 s).</summary>
    public TimeSpan PullInterval { get; init; } = TimeSpan.FromSeconds(5);

    /// <summary>Debounce de surveillance des fichiers locaux (~1 s).</summary>
    public TimeSpan Debounce { get; init; } = TimeSpan.FromSeconds(1);

    /// <summary>Backoff maximal entre deux tentatives hors ligne (5 min).</summary>
    public TimeSpan MaxBackoff { get; init; } = TimeSpan.FromMinutes(5);

    /// <summary>Surveiller les fichiers locaux (désactivé dans les tests).</summary>
    public bool WatchFiles { get; init; } = true;
}

/// <summary>
/// Moteur de synchro offline-first de Moskito. Un seul moteur pour tous les
/// modes : la différence est le <see cref="ISyncTransport"/> (serveur Moskito ou
/// dossier partagé) — le merge est identique.
/// Les fichiers locaux font foi pour l'application : le moteur tourne en tâche de
/// fond, pousse les modifications locales et applique les versions distantes plus
/// récentes. Hors ligne : tout reste utilisable, la file d'attente (état persisté)
/// est rejouée dès que le distant redevient joignable, avec backoff exponentiel.
/// Règle de conflit (LWW documentée) : si les deux côtés ont changé, la copie
/// locale est conservée en « *.conflict-&lt;date&gt; » puis la version distante est
/// appliquée — aucune donnée n'est jamais perdue. Tout ce qui transite est chiffré
/// côté client (voir <see cref="SyncCrypto"/>) ; sans secret de synchro, rien n'est
/// synchronisé.
/// </summary>
public sealed class SyncEngine : IAsyncDisposable
{
    private readonly IReadOnlyList<SyncBlobSpec> _blobs;
    private readonly ISyncTransport _transport;
    private readonly SyncStateStore _state;
    private readonly SyncEngineOptions _options;
    private readonly SemaphoreSlim _nudge = new(0, 1);
    private readonly object _stateLock = new();
    private readonly List<string> _conflicts = [];

    private FileChangeWatcher? _watcher;
    private Task? _loop;
    private CancellationTokenSource? _cts;
    private string? _secret;
    private int _failures;
    private SyncStatus _status = SyncStatus.Idle;
    private string _message = "Synchronisation inactive.";

    /// <summary>Issue d'un passage pour un blob, avec message d'erreur éventuel.</summary>
    private record BlobOutcome(Outcome Outcome, string? Error = null)
    {
        public static readonly BlobOutcome Ok = new(Outcome.Ok);
        public static readonly BlobOutcome Conflict = new(Outcome.Conflict);
    }

    public SyncEngine(IEnumerable<SyncBlobSpec> blobs, ISyncTransport transport, string statePath, SyncEngineOptions? options = null)
    {
        _blobs = blobs.ToList();
        _transport = transport;
        // État par transport : les versions n'ont de sens que pour le distant
        // courant — changer de mode ne casse jamais la continuité (voir
        // SyncStateStore).
        _state = new SyncStateStore(statePath, transport.StateKey);
        _options = options ?? new SyncEngineOptions();
    }

    /// <summary>Chaque changement d'état est publié (statut, dernière synchro, conflits).</summary>
    public event EventHandler<SyncStateInfo>? StateChanged;

    /// <summary>Émis après application d'un fichier distant (l'UI peut recharger ses données).</summary>
    public event EventHandler<SyncFileAppliedEventArgs>? FileApplied;

    /// <summary>Instantané d'état courant.</summary>
    public SyncStateInfo Current
    {
        get
        {
            lock (_stateLock) return Snapshot();
        }
    }

    /// <summary>Vrai si un secret de synchro est en mémoire (jamais persisté).</summary>
    public bool HasSecret => _secret != null;

    /// <summary>
    /// Définit le secret de synchro (mot de passe maître du coffre ou phrase
    /// secrète dédiée). Conservé en mémoire uniquement.
    /// </summary>
    public void SetSecret(string? secret)
    {
        _secret = string.IsNullOrEmpty(secret) ? null : secret;
        Nudge();
    }

    public void ClearSecret() => SetSecret(null);

    /// <summary>Réveille la boucle de fond (changement de fichier, action utilisateur).</summary>
    public void Nudge()
    {
        try { _nudge.Release(); }
        catch (SemaphoreFullException) { /* déjà réveillée */ }
    }

    /// <summary>Démarre la boucle de fond et la surveillance des fichiers.</summary>
    public void Start()
    {
        if (_loop != null) return;
        _cts = new CancellationTokenSource();

        if (_options.WatchFiles)
        {
            _watcher = new FileChangeWatcher(
                _blobs.Select(b => Path.GetDirectoryName(b.FilePath)).OfType<string>(),
                _blobs.Select(b => Path.GetFileName(b.FilePath)),
                _options.Debounce,
                Nudge);
        }

        _loop = Task.Run(() => LoopAsync(_cts.Token));
    }

    /// <summary>Arrête la boucle de fond (arrêt propre).</summary>
    public async Task StopAsync()
    {
        if (_cts != null)
        {
            await _cts.CancelAsync();
            if (_loop != null)
            {
                try { await _loop; }
                catch (OperationCanceledException) { /* arrêt demandé */ }
            }

            _cts.Dispose();
            _cts = null;
            _loop = null;
        }

        _watcher?.Dispose();
        _watcher = null;
    }

    /// <summary>Force un passage de synchronisation complet (bouton « Synchroniser maintenant »).</summary>
    public Task SyncNowAsync(CancellationToken ct = default) => RunOnceAsync(ct);

    /// <summary>
    /// Importe l'état distant (bouton « Importer l'état distant ») : chaque blob
    /// distant est appliqué localement, la copie locale existante est toujours
    /// conservée en « *.conflict-&lt;date&gt; » avant d'être remplacée.
    /// </summary>
    public async Task ImportRemoteAsync(CancellationToken ct = default)
    {
        SetState(SyncStatus.Syncing, "Import de l'état distant…");
        bool conflict = false;
        try
        {
            if (_secret is null)
            {
                SetState(SyncStatus.Idle, "En attente du secret de synchro (mot de passe maître ou phrase secrète).");
                return;
            }

            IReadOnlyDictionary<string, RemoteBlobInfo> remote = await _transport.ListAsync(ct);
            bool error = false;
            string errorMessage = string.Empty;
            foreach (SyncBlobSpec blob in _blobs)
            {
                if (!remote.ContainsKey(blob.Name)) continue;
                byte[]? local = ReadLocal(blob.FilePath);
                if (local != null)
                {
                    Backup(blob.FilePath, local);
                    conflict = true;
                }

                string? applyError = await ApplyRemoteAsync(blob, ct);
                if (applyError != null && !error)
                {
                    error = true;
                    errorMessage = $"« {blob.Name} » : {applyError}";
                }
            }

            _state.LastSyncUtc = DateTime.UtcNow;
            _state.Save();
            if (error) SetState(SyncStatus.Error, errorMessage);
            else SetState(conflict ? SyncStatus.Conflict : SyncStatus.Idle,
                conflict ? "État distant importé — copies locales conservées en *.conflict-<date>."
                         : "État distant importé.");
        }
        catch (OperationCanceledException) { throw; }
        catch (HttpRequestException ex) { _failures++; SetState(SyncStatus.Offline, "Distant injoignable : " + ex.Message); }
        catch (IOException ex) { _failures++; SetState(SyncStatus.Offline, "Dossier de synchro injoignable : " + ex.Message); }
        catch (Exception ex) { _failures++; SetState(SyncStatus.Error, ex.Message); }
    }

    /// <summary>
    /// Un passage complet : pousse les fichiers locaux modifiés, applique les
    /// versions distantes plus récentes, signale les conflits (LWW + backup).
    /// </summary>
    public async Task RunOnceAsync(CancellationToken ct = default)
    {
        SetState(SyncStatus.Syncing, "Synchronisation en cours…");
        try
        {
            if (_secret is null)
            {
                SetState(SyncStatus.Idle, "En attente du secret de synchro (mot de passe maître ou phrase secrète).");
                return;
            }

            IReadOnlyDictionary<string, RemoteBlobInfo> remote = await _transport.ListAsync(ct);
            bool conflict = false;
            bool error = false;
            string errorMessage = string.Empty;

            foreach (SyncBlobSpec blob in _blobs)
            {
                ct.ThrowIfCancellationRequested();
                BlobOutcome outcome = await SyncBlobAsync(blob, remote, ct);
                if (outcome.Outcome == Outcome.Conflict) conflict = true;
                if (outcome.Outcome == Outcome.Error && !error)
                {
                    error = true;
                    errorMessage = $"« {blob.Name} » : {outcome.Error ?? "erreur de synchronisation"}";
                }
            }

            _state.LastSyncUtc = DateTime.UtcNow;
            _state.Save();
            _failures = 0;

            if (error) SetState(SyncStatus.Error, errorMessage);
            else if (conflict) SetState(SyncStatus.Conflict, "Conflit(s) : la copie locale a été conservée en *.conflict-<date>, la version distante a été appliquée.");
            else SetState(SyncStatus.Idle, "Synchronisé.");
        }
        catch (OperationCanceledException) { throw; }
        catch (HttpRequestException ex) { _failures++; SetState(SyncStatus.Offline, "Distant injoignable : " + ex.Message); }
        catch (IOException ex) { _failures++; SetState(SyncStatus.Offline, "Dossier de synchro injoignable : " + ex.Message); }
        catch (Exception ex) { _failures++; SetState(SyncStatus.Error, ex.Message); }
    }

    // ----- Synchro d'un blob (règle de fusion, identique quel que soit le transport) -----

    private enum Outcome { Ok, Conflict, Error }

    private async Task<BlobOutcome> SyncBlobAsync(SyncBlobSpec blob, IReadOnlyDictionary<string, RemoteBlobInfo> remote, CancellationToken ct)
    {
        (string? localHash, long remoteVersion, string? remoteHash) = _state.Get(blob.Name);
        byte[]? local = ReadLocal(blob.FilePath);
        string? hash = local == null ? null : SyncStateStore.Hash(local);
        bool localChanged = hash != localHash;

        if (!remote.TryGetValue(blob.Name, out RemoteBlobInfo? info))
        {
            // Pas de blob distant : on pousse le local s'il existe et a changé.
            // Les suppressions locales ne se propagent jamais (règle sans perte).
            if (local != null && localChanged)
            {
                try
                {
                    byte[] cipher = SyncCrypto.Encrypt(local, _secret!);
                    RemoteBlobInfo created = await _transport.PutAsync(blob.Name, cipher, 0, ct);
                    _state.Set(blob.Name, hash, created.Version, SyncStateStore.Hash(cipher));
                }
                catch (SyncConflictException)
                {
                    // Le distant vient d'apparaître : reprise au passage suivant.
                }
            }

            return BlobOutcome.Ok;
        }

        // « Réécrit en place » : même version mais empreinte distante différente —
        // deux écrivains sans coordination (client de fichiers qui écrase). Le
        // changement de version domine : le cas normal reste un simple pull.
        bool remoteRewritten = info.Version == remoteVersion && info.ContentHash != null
            && remoteHash != null && info.ContentHash != remoteHash;
        bool remoteChanged = info.Version != remoteVersion || remoteRewritten;
        bool firstEncounter = remoteVersion == 0;

        if (localChanged && local != null)
        {
            if (!remoteChanged)
            {
                // Distant inchangé depuis notre dernière synchro : poussée simple.
                try
                {
                    byte[] cipher = SyncCrypto.Encrypt(local, _secret!);
                    RemoteBlobInfo updated = await _transport.PutAsync(blob.Name, cipher, remoteVersion, ct);
                    _state.Set(blob.Name, hash, updated.Version, SyncStateStore.Hash(cipher));
                    return BlobOutcome.Ok;
                }
                catch (SyncConflictException)
                {
                    // Le distant a bougé malgré tout : on retombe sur le cas de conflit.
                }
            }
            else if (firstEncounter && !RemoteIsNewer(blob.FilePath, info))
            {
                // Première rencontre avec un distant peuplé (changement de mode,
                // nouvelle machine) et le local est le plus récent : l'état local
                // reste la référence — poussée complète par-dessus le distant.
                try
                {
                    byte[] cipher = SyncCrypto.Encrypt(local, _secret!);
                    RemoteBlobInfo updated = await _transport.PutAsync(blob.Name, cipher, info.Version, ct);
                    _state.Set(blob.Name, hash, updated.Version, SyncStateStore.Hash(cipher));
                }
                catch (SyncConflictException)
                {
                    // Écriture concurrente : reprise au passage suivant.
                }

                return BlobOutcome.Ok;
            }

            // Les deux côtés ont changé (ou première rencontre avec un distant
            // plus récent) : conflit LWW — backup local puis application du
            // distant. Jamais de perte : la copie locale est conservée.
            Backup(blob.FilePath, local);
            string? applyError = await ApplyRemoteAsync(blob, ct);
            return applyError == null ? BlobOutcome.Conflict : new BlobOutcome(Outcome.Error, applyError);
        }

        // Local inchangé : le distant plus récent s'applique localement.
        if (remoteChanged)
        {
            // Réécriture en place du distant : la copie locale (dernière version
            // synchronisée) est conservée avant l'application.
            if (remoteRewritten && local != null) Backup(blob.FilePath, local);

            string? applyError = await ApplyRemoteAsync(blob, ct);
            if (applyError != null) return new BlobOutcome(Outcome.Error, applyError);
            return remoteRewritten ? BlobOutcome.Conflict : BlobOutcome.Ok;
        }

        return BlobOutcome.Ok;
    }

    /// <summary>
    /// Première rencontre avec un distant peuplé : LWW par horodatage — le plus
    /// récent l'emporte. La date de mise à jour distante est comparée à la
    /// dernière écriture du fichier local (horloges des machines, appréciées au
    /// plus près). En cas de doute, le distant l'emporte : la copie locale est
    /// de toute façon conservée en « *.conflict-&lt;date&gt; ».
    /// </summary>
    private static bool RemoteIsNewer(string filePath, RemoteBlobInfo info)
    {
        try
        {
            return info.UpdatedUtc > File.GetLastWriteTimeUtc(filePath);
        }
        catch (IOException)
        {
            return true;
        }
    }

    /// <summary>
    /// Applique le contenu distant (déchiffré) au fichier local, écriture atomique.
    /// Renvoie un message d'erreur ou null si réussi. En cas d'échec de
    /// déchiffrement, le fichier local n'est jamais touché.
    /// </summary>
    private async Task<string?> ApplyRemoteAsync(SyncBlobSpec blob, CancellationToken ct)
    {
        RemoteBlobContent? content = await _transport.GetAsync(blob.Name, ct);
        if (content == null) return null; // Disparu entre-temps : rien à appliquer.

        byte[] plain;
        try
        {
            plain = SyncCrypto.Decrypt(content.Content, _secret!);
        }
        catch (SyncCryptoException ex)
        {
            return $"impossible de déchiffrer : {ex.Message}";
        }

        WriteAtomic(blob.FilePath, plain);
        _state.Set(blob.Name, SyncStateStore.Hash(plain), content.Info.Version, SyncStateStore.Hash(content.Content));
        FileApplied?.Invoke(this, new SyncFileAppliedEventArgs(blob.Name, blob.FilePath));
        return null;
    }

    /// <summary>Conserve la copie locale sous « fichier.conflict-AAAAJJMM-HHMMSS » (jamais écrasée).</summary>
    private void Backup(string filePath, byte[] content)
    {
        string basePath = filePath + ".conflict-" + DateTime.Now.ToString("yyyyMMdd-HHmmss");
        string target = basePath;
        int suffix = 2;
        while (File.Exists(target)) target = basePath + "-" + suffix++;

        File.WriteAllBytes(target, content);
        lock (_stateLock) _conflicts.Add(Path.GetFileName(target));
    }

    private static byte[]? ReadLocal(string filePath)
    {
        try
        {
            return File.Exists(filePath) ? File.ReadAllBytes(filePath) : null;
        }
        catch (IOException)
        {
            // Fichier en cours d'écriture : repris au passage suivant.
            return null;
        }
    }

    private static void WriteAtomic(string filePath, byte[] content)
    {
        string? directory = Path.GetDirectoryName(filePath);
        if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
        string temp = filePath + "." + Guid.NewGuid().ToString("N") + ".tmp";
        File.WriteAllBytes(temp, content);
        File.Move(temp, filePath, overwrite: true);
    }

    // ----- Boucle de fond -----

    private async Task LoopAsync(CancellationToken ct)
    {
        while (!ct.IsCancellationRequested)
        {
            try
            {
                await RunOnceAsync(ct);
            }
            catch (OperationCanceledException)
            {
                return;
            }
            catch (Exception)
            {
                _failures++; // Sécurité : RunOnce signale déjà ses erreurs.
            }

            TimeSpan delay = _failures == 0 ? _options.PullInterval : Backoff();
            try
            {
                await _nudge.WaitAsync(delay, ct);
            }
            catch (OperationCanceledException)
            {
                return;
            }
        }
    }

    /// <summary>Backoff exponentiel : 5 s, 10 s, 20 s… plafonné (serveur injoignable).</summary>
    private TimeSpan Backoff()
    {
        double seconds = Math.Min(_options.MaxBackoff.TotalSeconds, 5 * Math.Pow(2, Math.Min(_failures - 1, 6)));
        return TimeSpan.FromSeconds(seconds);
    }

    // ----- État -----

    private void SetState(SyncStatus status, string message)
    {
        SyncStateInfo info;
        lock (_stateLock)
        {
            _status = status;
            _message = message;
            info = Snapshot();
        }

        StateChanged?.Invoke(this, info);
    }

    private SyncStateInfo Snapshot() => new(_status, _state.LastSyncUtc, _message, _conflicts.ToList());

    public async ValueTask DisposeAsync()
    {
        await StopAsync();
        // Le transport (ex. client HTTP) est libéré avec le moteur.
        (_transport as IDisposable)?.Dispose();
    }
}
