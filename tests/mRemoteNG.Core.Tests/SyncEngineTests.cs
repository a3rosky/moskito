using System.Net.Http;
using Moskito.Sync;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Moteur de synchro offline-first : poussée des modifications locales, pull des
/// versions distantes, conflits LWW (backup *.conflict-&lt;date&gt;), file d'attente
/// hors ligne, secret obligatoire — jamais de perte de données.
/// </summary>
public class SyncEngineTests : IDisposable
{
    private const string Secret = "D3mo-P@ss";

    private readonly string _testDir;
    private readonly string _filePath;
    private readonly string _statePath;

    public SyncEngineTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-sync-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
        _filePath = Path.Combine(_testDir, "connections.xml");
        _statePath = Path.Combine(_testDir, "sync-state.json");
    }

    public void Dispose()
    {
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    /// <summary>Transport en mémoire : joue le serveur de synchro (versions, If-Match).</summary>
    private sealed class FakeTransport : ISyncTransport
    {
        public readonly Dictionary<string, (long Version, byte[] Content)> Store = new();
        public bool Offline;
        public int PutCount;

        private void CheckOnline()
        {
            if (Offline) throw new HttpRequestException("connexion refusée (simulation)");
        }

        public Task<IReadOnlyDictionary<string, RemoteBlobInfo>> ListAsync(CancellationToken ct = default)
        {
            CheckOnline();
            Dictionary<string, RemoteBlobInfo> result = Store.ToDictionary(
                e => e.Key,
                e => new RemoteBlobInfo(e.Key, e.Value.Version, DateTime.UtcNow));
            return Task.FromResult((IReadOnlyDictionary<string, RemoteBlobInfo>)result);
        }

        public Task<RemoteBlobContent> GetAsync(string name, CancellationToken ct = default)
        {
            CheckOnline();
            if (!Store.TryGetValue(name, out (long Version, byte[] Content) entry))
                return Task.FromResult<RemoteBlobContent>(null);

            return Task.FromResult(new RemoteBlobContent(
                new RemoteBlobInfo(name, entry.Version, DateTime.UtcNow), entry.Content));
        }

        public Task<RemoteBlobInfo> PutAsync(string name, byte[] content, long ifMatch, CancellationToken ct = default)
        {
            CheckOnline();
            PutCount++;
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

    private SyncEngine NewEngine(ISyncTransport transport, bool withSecret = true)
    {
        SyncEngine engine = new(
            new[] { new SyncBlobSpec("connections", _filePath) },
            transport,
            _statePath,
            new SyncEngineOptions { WatchFiles = false });
        if (withSecret) engine.SetSecret(Secret);
        return engine;
    }

    private void WriteLocal(string content) => File.WriteAllText(_filePath, content);

    // ----- Poussée -----

    [Fact]
    public async Task PremiereSynchro_PousseLeLocalChiffre()
    {
        FakeTransport transport = new();
        WriteLocal("connexions v1");
        await using SyncEngine engine = NewEngine(transport);

        await engine.RunOnceAsync();

        (long version, byte[] content) = transport.Store["connections"];
        Assert.Equal(1, version);
        Assert.Equal("connexions v1"u8.ToArray(), SyncCrypto.Decrypt(content, Secret));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);
    }

    [Fact]
    public async Task ModificationLocale_RePoussee()
    {
        FakeTransport transport = new();
        WriteLocal("v1");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        WriteLocal("v2");
        await engine.RunOnceAsync();

        (long version, byte[] content) = transport.Store["connections"];
        Assert.Equal(2, version);
        Assert.Equal("v2"u8.ToArray(), SyncCrypto.Decrypt(content, Secret));
    }

    [Fact]
    public async Task ServeurNeVoitJamaisLeContenuEnClair()
    {
        FakeTransport transport = new();
        WriteLocal("mot-de-passe-demo-caché");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        byte[] stored = transport.Store["connections"].Content;
        byte[] needle = "mot-de-passe-demo"u8.ToArray();
        Assert.True(IndexOf(stored, needle) < 0, "Fragment en clair détecté dans le blob distant.");
    }

    /// <summary>Recherche d'une sous-séquence d'octets.</summary>
    private static int IndexOf(byte[] haystack, byte[] needle)
    {
        for (int i = 0; i <= haystack.Length - needle.Length; i++)
        {
            bool found = true;
            for (int j = 0; j < needle.Length; j++)
            {
                if (haystack[i + j] != needle[j]) { found = false; break; }
            }
            if (found) return i;
        }
        return -1;
    }

    // ----- Pull -----

    [Fact]
    public async Task VersionDistantePlusRecente_AppliqueeEnLocal()
    {
        FakeTransport transport = new();
        WriteLocal("v1 locale");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        // Une autre machine pousse v2.
        transport.Store["connections"] = (2, SyncCrypto.Encrypt("v2 distante"u8.ToArray(), Secret));
        await engine.RunOnceAsync();

        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);
    }

    [Fact]
    public async Task ImportRemote_RemplaceLeLocalMaisSauvegardeLaCopieLocale()
    {
        FakeTransport transport = new();
        WriteLocal("v1 locale");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        transport.Store["connections"] = (2, SyncCrypto.Encrypt("v2 distante"u8.ToArray(), Secret));
        WriteLocal("v3 locale non poussée");
        await engine.ImportRemoteAsync();

        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
        string[] backups = Directory.GetFiles(_testDir, "connections.xml.conflict-*");
        Assert.Single(backups);
        Assert.Equal("v3 locale non poussée", File.ReadAllText(backups[0]));
    }

    // ----- Conflits -----

    [Fact]
    public async Task Conflit_DeuxCotesModifies_BackupLocalPuisDistantApplique()
    {
        FakeTransport transport = new();
        WriteLocal("v1");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        // L'autre machine pousse v2 pendant qu'on modifie en local.
        transport.Store["connections"] = (2, SyncCrypto.Encrypt("v2 distante"u8.ToArray(), Secret));
        WriteLocal("v2 locale concurrente");
        await engine.RunOnceAsync();

        // LWW documenté : le distant s'applique, la copie locale est conservée.
        Assert.Equal("v2 distante", File.ReadAllText(_filePath));
        string[] backups = Directory.GetFiles(_testDir, "connections.xml.conflict-*");
        Assert.Single(backups);
        Assert.Equal("v2 locale concurrente", File.ReadAllText(backups[0]));
        Assert.Equal(SyncStatus.Conflict, engine.Current.Status);
        Assert.Single(engine.Current.Conflicts);
    }

    [Fact]
    public async Task Conflit_NePerdJamaisLaCopieLocale()
    {
        FakeTransport transport = new();
        WriteLocal("précieux");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        transport.Store["connections"] = (2, SyncCrypto.Encrypt("autre"u8.ToArray(), Secret));
        WriteLocal("précieux modifié");
        await engine.RunOnceAsync();

        // Toutes les données locales restent lisibles quelque part.
        string[] contents = Directory.GetFiles(_testDir, "connections.xml*").Select(File.ReadAllText).ToArray();
        Assert.Contains("précieux modifié", contents);
    }

    // ----- Offline-first -----

    [Fact]
    public async Task HorsLigne_EtatOffline_PuisRepriseAvecLaFileDAttente()
    {
        FakeTransport transport = new();
        WriteLocal("v1");
        await using SyncEngine engine = NewEngine(transport);

        transport.Offline = true;
        await engine.RunOnceAsync();
        Assert.Equal(SyncStatus.Offline, engine.Current.Status);
        Assert.Empty(transport.Store);

        // Le réseau revient : la modification en attente est poussée.
        transport.Offline = false;
        WriteLocal("v2 en attente");
        await engine.RunOnceAsync();

        Assert.Equal("v2 en attente"u8.ToArray(), SyncCrypto.Decrypt(transport.Store["connections"].Content, Secret));
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);
    }

    [Fact]
    public async Task FileDAttente_PersisteeEntreLesSessions()
    {
        FakeTransport transport = new();
        WriteLocal("v1");
        SyncEngine first = NewEngine(transport);
        transport.Offline = true;
        await first.RunOnceAsync();
        await first.DisposeAsync(); // état sauvegardé sur disque

        transport.Offline = false;
        WriteLocal("v2 persistante");
        await using SyncEngine second = NewEngine(transport);
        await second.RunOnceAsync();

        Assert.Equal("v2 persistante"u8.ToArray(), SyncCrypto.Decrypt(transport.Store["connections"].Content, Secret));
    }

    // ----- Secret -----

    [Fact]
    public async Task SansSecret_RienNEstSynchronise()
    {
        FakeTransport transport = new();
        WriteLocal("données sensibles");
        await using SyncEngine engine = NewEngine(transport, withSecret: false);

        await engine.RunOnceAsync();

        Assert.Empty(transport.Store);
        Assert.Equal(SyncStatus.Idle, engine.Current.Status);
    }

    [Fact]
    public async Task SecretIncorrect_NEcraseJamaisLeLocal()
    {
        FakeTransport transport = new();
        WriteLocal("contenu local");
        await using SyncEngine engine = NewEngine(transport);
        await engine.RunOnceAsync();

        // Le distant est chiffré avec un autre secret : le local doit rester intact.
        transport.Store["connections"] = (2, SyncCrypto.Encrypt("distant"u8.ToArray(), "autre-secret"));
        await engine.RunOnceAsync();

        Assert.Equal("contenu local", File.ReadAllText(_filePath));
        Assert.Equal(SyncStatus.Error, engine.Current.Status);
    }
}
