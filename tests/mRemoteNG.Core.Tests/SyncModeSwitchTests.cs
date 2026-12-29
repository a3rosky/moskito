using Moskito.Sync;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Changement de mode de synchro (serveur ↔ dossier partagé) sans perte de
/// données : l'état local reste la référence, le premier cycle sur un nouveau
/// transport pousse l'intégralité du local, les blobs distants plus récents
/// s'appliquent selon les mêmes règles de merge (LWW sans perte). Le moteur est
/// unique : seuls les transports diffèrent. Fixtures fictives uniquement.
/// </summary>
public class SyncModeSwitchTests : IDisposable
{
    private const string Secret = "D3mo-P@ss";

    private readonly string _testDir;
    private readonly string _filePath;
    private readonly string _statePath;
    private readonly string _folder;

    public SyncModeSwitchTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-switch-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
        _filePath = Path.Combine(_testDir, "connections.xml");
        _statePath = Path.Combine(_testDir, "sync-state.json");
        _folder = Path.Combine(_testDir, "partage");
    }

    public void Dispose()
    {
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    /// <summary>Transport en mémoire avec clé d'état paramétrable (joue le serveur Moskito).</summary>
    private sealed class FakeTransport : ISyncTransport
    {
        private readonly string _stateKey;
        public readonly Dictionary<string, (long Version, byte[] Content)> Store = new();

        public FakeTransport(string stateKey = "default") => _stateKey = stateKey;

        public string StateKey => _stateKey;

        public Task<IReadOnlyDictionary<string, RemoteBlobInfo>> ListAsync(CancellationToken ct = default)
        {
            Dictionary<string, RemoteBlobInfo> result = Store.ToDictionary(
                e => e.Key, e => new RemoteBlobInfo(e.Key, e.Value.Version, DateTime.UtcNow));
            return Task.FromResult((IReadOnlyDictionary<string, RemoteBlobInfo>)result);
        }

        public Task<RemoteBlobContent> GetAsync(string name, CancellationToken ct = default)
        {
            if (!Store.TryGetValue(name, out (long Version, byte[] Content) entry))
                return Task.FromResult<RemoteBlobContent>(null);

            return Task.FromResult(new RemoteBlobContent(
                new RemoteBlobInfo(name, entry.Version, DateTime.UtcNow), entry.Content));
        }

        public Task<RemoteBlobInfo> PutAsync(string name, byte[] content, long ifMatch, CancellationToken ct = default)
        {
            if (Store.TryGetValue(name, out (long Version, byte[] Content) entry))
            {
                if (ifMatch != entry.Version)
                    throw new SyncConflictException("version obsolète", entry.Version);
            }
            else if (ifMatch != 0)
            {
                throw new SyncConflictException("version obsolète", 0);
            }

            long version = (Store.TryGetValue(name, out (long Version, byte[] Content) current) ? current.Version : 0) + 1;
            Store[name] = (version, content);
            return Task.FromResult(new RemoteBlobInfo(name, version, DateTime.UtcNow));
        }
    }

    private SyncEngine NewEngine(ISyncTransport transport, string filePath = null, string statePath = null)
    {
        SyncEngine engine = new(
            new[] { new SyncBlobSpec("connections", filePath ?? _filePath) },
            transport,
            statePath ?? _statePath,
            new SyncEngineOptions { WatchFiles = false });
        engine.SetSecret(Secret);
        return engine;
    }

    private static byte[] Chiffre(string contenu) => SyncCrypto.Encrypt(System.Text.Encoding.UTF8.GetBytes(contenu), Secret);

    /// <summary>Écrit un blob de dossier partagé avec un horodatage arbitraire (enveloppe du protocole).</summary>
    private static void EcrireBlobDossier(string folder, string name, long version, DateTime updatedUtc, byte[] cipher)
    {
        Directory.CreateDirectory(folder);
        string date = updatedUtc.ToString("yyyy-MM-dd'T'HH:mm:ss'Z'", System.Globalization.CultureInfo.InvariantCulture);
        string json = $"{{\"version\":{version},\"updatedUtc\":\"{date}\",\"content\":\"{Convert.ToBase64String(cipher)}\"}}";
        File.WriteAllText(Path.Combine(folder, name + ".blob"), json);
    }

    // ----- Moteur sur le transport dossier -----

    [Fact]
    public async Task DossierPartage_PousseLeLocalChiffre()
    {
        File.WriteAllText(_filePath, "connexions v1");
        await using SyncEngine engine = NewEngine(new FolderSyncTransport(_folder));

        await engine.RunOnceAsync();

        RemoteBlobContent read = await new FolderSyncTransport(_folder).GetAsync("connections");
        Assert.Equal("connexions v1"u8.ToArray(), SyncCrypto.Decrypt(read.Content, Secret));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);

        // Le fichier partagé ne contient jamais le contenu en clair.
        string brut = File.ReadAllText(Path.Combine(_folder, "connections.blob"));
        Assert.DoesNotContain("connexions v1", brut);
    }

    [Fact]
    public async Task DossierPartage_DeuxMachines_EchangentSansServeur()
    {
        string fileA = Path.Combine(_testDir, "machine-a.xml");
        string fileB = Path.Combine(_testDir, "machine-b.xml");

        // La machine A pousse.
        File.WriteAllText(fileA, "v1 commune");
        await using (SyncEngine a = NewEngine(new FolderSyncTransport(_folder), fileA, Path.Combine(_testDir, "etat-a.json")))
            await a.RunOnceAsync();

        // La machine B récupère (première rencontre, pas de local).
        await using (SyncEngine b = NewEngine(new FolderSyncTransport(_folder), fileB, Path.Combine(_testDir, "etat-b.json")))
            await b.RunOnceAsync();
        Assert.Equal("v1 commune", File.ReadAllText(fileB));

        // B modifie, A reçoit — merge identique au mode serveur.
        File.WriteAllText(fileB, "v2 de B");
        await using (SyncEngine b2 = NewEngine(new FolderSyncTransport(_folder), fileB, Path.Combine(_testDir, "etat-b.json")))
            await b2.RunOnceAsync();
        await using (SyncEngine a2 = NewEngine(new FolderSyncTransport(_folder), fileA, Path.Combine(_testDir, "etat-a.json")))
            await a2.RunOnceAsync();

        Assert.Equal("v2 de B", File.ReadAllText(fileA));
    }

    [Fact]
    public async Task DossierPartage_FichierAbime_IgnoreEtLocalIntact()
    {
        File.WriteAllText(_filePath, "v1");
        await using SyncEngine engine = NewEngine(new FolderSyncTransport(_folder));
        await engine.RunOnceAsync();

        // Téléchargement interrompu du client de fichiers : repris au tour suivant.
        File.WriteAllText(Path.Combine(_folder, "connections.blob"), "{\"version\":9,\"cont");
        await engine.RunOnceAsync();
        Assert.Equal("v1", File.ReadAllText(_filePath));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);

        // Le fichier redevient valide : la synchro reprend.
        EcrireBlobDossier(_folder, "connections", 2, DateTime.UtcNow, Chiffre("v2 distante"));
        await engine.RunOnceAsync();
        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
    }

    [Fact]
    public async Task DossierPartage_ReecritureEnPlace_DetecteeEtSauvegardee()
    {
        File.WriteAllText(_filePath, "v1");
        await using SyncEngine engine = NewEngine(new FolderSyncTransport(_folder));
        await engine.RunOnceAsync();

        // Un autre écrivain remplace le contenu sans coordination (même version) :
        // l'empreinte distante trahit la réécriture, la copie locale est conservée.
        EcrireBlobDossier(_folder, "connections", 1, DateTime.UtcNow, Chiffre("v1 concurrente"));
        await engine.RunOnceAsync();

        Assert.Equal("v1 concurrente", File.ReadAllText(_filePath));
        string[] backups = Directory.GetFiles(_testDir, "connections.xml.conflict-*");
        Assert.Single(backups);
        Assert.Equal("v1", File.ReadAllText(backups[0]));
        Assert.Equal(SyncStatus.Conflict, engine.Current.Status);
    }

    // ----- Changement de mode sans perte -----

    [Fact]
    public async Task SwitchServeurVersDossier_PremierCyclePousseTout()
    {
        FakeTransport serveur = new("server:demo");
        File.WriteAllText(_filePath, "contenu local");
        await using (SyncEngine engine = NewEngine(serveur))
            await engine.RunOnceAsync();
        Assert.Equal(1, serveur.Store["connections"].Version);

        // Changement de mode : le local — même inchangé — est poussé en entier
        // vers le nouveau transport.
        FolderSyncTransport dossier = new(_folder);
        await using (SyncEngine engine2 = NewEngine(dossier))
            await engine2.RunOnceAsync();

        RemoteBlobContent read = await dossier.GetAsync("connections");
        Assert.Equal("contenu local"u8.ToArray(), SyncCrypto.Decrypt(read.Content, Secret));
    }

    [Fact]
    public async Task SwitchVersDossier_DistantPlusRecent_AppliqueAvecBackup()
    {
        // Le dossier contient déjà un blob plus récent qu'une autre machine.
        EcrireBlobDossier(_folder, "connections", 1, DateTime.UtcNow, Chiffre("v2 distante"));
        File.WriteAllText(_filePath, "v1 locale");
        File.SetLastWriteTimeUtc(_filePath, DateTime.UtcNow.AddDays(-2));

        await using SyncEngine engine = NewEngine(new FolderSyncTransport(_folder));
        await engine.RunOnceAsync();

        // Le distant plus récent s'applique, la copie locale est conservée.
        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
        string[] backups = Directory.GetFiles(_testDir, "connections.xml.conflict-*");
        Assert.Single(backups);
        Assert.Equal("v1 locale", File.ReadAllText(backups[0]));
        Assert.Equal(SyncStatus.Conflict, engine.Current.Status);
    }

    [Fact]
    public async Task SwitchVersDossier_LocalPlusRecent_PousseParDessusLeDistant()
    {
        // Le dossier contient un blob plus ancien (ancienne synchro d'une autre machine).
        EcrireBlobDossier(_folder, "connections", 7, new DateTime(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc), Chiffre("vieux contenu"));
        File.WriteAllText(_filePath, "contenu neuf");

        await using SyncEngine engine = NewEngine(new FolderSyncTransport(_folder));
        await engine.RunOnceAsync();

        // L'état local reste la référence : poussée complète par-dessus le distant,
        // versions monotones, aucune copie locale perdue.
        RemoteBlobContent read = await new FolderSyncTransport(_folder).GetAsync("connections");
        Assert.Equal(8, read.Info.Version);
        Assert.Equal("contenu neuf"u8.ToArray(), SyncCrypto.Decrypt(read.Content, Secret));
        Assert.Equal("contenu neuf", File.ReadAllText(_filePath));
        Assert.Empty(Directory.GetFiles(_testDir, "connections.xml.conflict-*"));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);
    }

    [Fact]
    public async Task SwitchRetourServeur_ReprendOuCArrete()
    {
        FakeTransport serveur = new("server:demo");
        File.WriteAllText(_filePath, "v1");
        await using (SyncEngine e1 = NewEngine(serveur))
            await e1.RunOnceAsync();

        // Mode dossier : la modification locale est poussée vers le dossier.
        File.WriteAllText(_filePath, "v2");
        await using (SyncEngine e2 = NewEngine(new FolderSyncTransport(_folder)))
            await e2.RunOnceAsync();
        Assert.Equal("v2"u8.ToArray(), SyncCrypto.Decrypt(
            (await new FolderSyncTransport(_folder).GetAsync("connections")).Content, Secret));

        // Retour au serveur : chaque transport reprend sa propre file d'attente.
        await using (SyncEngine e3 = NewEngine(serveur))
            await e3.RunOnceAsync();
        Assert.Equal(2, serveur.Store["connections"].Version);
        Assert.Equal("v2"u8.ToArray(), SyncCrypto.Decrypt(serveur.Store["connections"].Content, Secret));
    }

    // ----- Merge identique sur les deux transports -----

    /// <summary>
    /// Scénario de conflit de référence : les deux côtés modifient le même blob.
    /// La règle (LWW sans perte) doit être identique quel que soit le transport.
    /// </summary>
    private async Task VerifierConflitLww(ISyncTransport transport, Func<ISyncTransport, Task> pousseDistant)
    {
        File.WriteAllText(_filePath, "v1");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        // L'autre machine pousse v2 pendant qu'on modifie en local.
        await pousseDistant(transport);
        File.WriteAllText(_filePath, "v2 locale concurrente");
        await engine.RunOnceAsync();

        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
        string[] backups = Directory.GetFiles(_testDir, "connections.xml.conflict-*");
        Assert.Single(backups);
        Assert.Equal("v2 locale concurrente", File.ReadAllText(backups[0]));
        Assert.Equal(SyncStatus.Conflict, engine.Current.Status);
    }

    [Fact]
    public async Task Conflit_LwwIdentique_SurLeServeur()
    {
        FakeTransport transport = new("server:demo");
        await VerifierConflitLww(transport, t =>
        {
            ((FakeTransport)t).Store["connections"] = (2, Chiffre("v2 distante"));
            return Task.CompletedTask;
        });
    }

    [Fact]
    public async Task Conflit_LwwIdentique_SurLeDossierPartage()
    {
        await VerifierConflitLww(new FolderSyncTransport(_folder),
            t => t.PutAsync("connections", Chiffre("v2 distante"), 1));
    }

    // ----- État par transport (sync-state.json) -----

    [Fact]
    public void Etat_MigrationAncienFormat()
    {
        // Format antérieur aux modes multiples : une seule section implicite.
        File.WriteAllText(_statePath,
            "{\"LastSyncUtc\":\"2026-01-01T00:00:00Z\",\"Blobs\":{\"connections\":{\"LocalHash\":\"abc\",\"RemoteVersion\":5}}}");

        SyncStateStore store = new(_statePath, "server:demo");
        (string localHash, long remoteVersion, string remoteHash) = store.Get("connections");
        Assert.Equal("abc", localHash);
        Assert.Equal(5, remoteVersion);
        Assert.Null(remoteHash);

        // La migration est persistée et lisible par la suite.
        store.Save();
        SyncStateStore relu = new(_statePath, "server:demo");
        Assert.Equal(5, relu.Get("connections").RemoteVersion);
    }

    [Fact]
    public void Etat_SectionsIndependantesParTransport()
    {
        SyncStateStore serveur = new(_statePath, "server:demo");
        serveur.Set("connections", "hash-serveur", 3, "empreinte-3");
        serveur.Save();

        // Un nouveau transport repart d'une section neuve (premier cycle = poussée complète).
        SyncStateStore dossier = new(_statePath, "folder:demo");
        (string localHash, long remoteVersion, _) = dossier.Get("connections");
        Assert.Null(localHash);
        Assert.Equal(0, remoteVersion);

        // Revenir à un ancien transport reprend exactement où la synchro s'était arrêtée.
        SyncStateStore serveur2 = new(_statePath, "server:demo");
        (string localHash2, long remoteVersion2, string remoteHash2) = serveur2.Get("connections");
        Assert.Equal("hash-serveur", localHash2);
        Assert.Equal(3, remoteVersion2);
        Assert.Equal("empreinte-3", remoteHash2);
    }
}
