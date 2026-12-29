using Moskito.Sync;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Transport « dossier partagé » : round-trip des blobs chiffrés, versions
/// monotones, écriture conditionnelle (If-Match), lecture tolérante des
/// fichiers en cours d'écriture (repris au tour suivant), écriture atomique.
/// Fixtures fictives uniquement.
/// </summary>
public class SyncFolderTransportTests : IDisposable
{
    private readonly string _testDir;
    private readonly string _folder;

    public SyncFolderTransportTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-folder-" + Guid.NewGuid().ToString("N"));
        _folder = Path.Combine(_testDir, "partage");
        Directory.CreateDirectory(_folder);
    }

    public void Dispose()
    {
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    private FolderSyncTransport NewTransport() => new(_folder);

    private static byte[] Blob(string content) => "MKSV1-factice-"u8.ToArray().Concat(System.Text.Encoding.UTF8.GetBytes(content)).ToArray();

    // ----- Round-trip -----

    [Fact]
    public async Task CreationPuisLecture_RoundTrip()
    {
        FolderSyncTransport transport = NewTransport();
        byte[] content = Blob("connexions v1");

        RemoteBlobInfo created = await transport.PutAsync("connections", content, 0);

        Assert.Equal(1, created.Version);
        Assert.Equal(SyncStateStore.Hash(content), created.ContentHash);

        RemoteBlobContent read = await transport.GetAsync("connections");
        Assert.NotNull(read);
        Assert.Equal(content, read.Content);
        Assert.Equal(1, read.Info.Version);

        IReadOnlyDictionary<string, RemoteBlobInfo> list = await transport.ListAsync();
        Assert.Single(list);
        Assert.Equal(1, list["connections"].Version);
    }

    [Fact]
    public async Task BlobInconnu_RetourneNull()
    {
        FolderSyncTransport transport = NewTransport();
        Assert.Null(await transport.GetAsync("connections"));
        Assert.Empty(await transport.ListAsync());
    }

    // ----- Versions -----

    [Fact]
    public async Task Versions_Monotones()
    {
        FolderSyncTransport transport = NewTransport();
        await transport.PutAsync("connections", Blob("v1"), 0);
        RemoteBlobInfo v2 = await transport.PutAsync("connections", Blob("v2"), 1);
        RemoteBlobInfo v3 = await transport.PutAsync("connections", Blob("v3"), 2);

        Assert.Equal(2, v2.Version);
        Assert.Equal(3, v3.Version);
        Assert.Equal(3, (await transport.GetAsync("connections"))!.Info.Version);
    }

    [Fact]
    public async Task IfMatchZero_CreationSeule_RefuseLEcrasement()
    {
        FolderSyncTransport transport = NewTransport();
        await transport.PutAsync("connections", Blob("v1"), 0);

        SyncConflictException conflict = await Assert.ThrowsAsync<SyncConflictException>(
            () => transport.PutAsync("connections", Blob("v2"), 0));
        Assert.Equal(1, conflict.CurrentVersion);

        // Le contenu initial n'a pas été touché.
        Assert.Equal(Blob("v1"), (await transport.GetAsync("connections"))!.Content);
    }

    [Fact]
    public async Task IfMatchObsolete_ConflitAvecLaVersionCourante()
    {
        FolderSyncTransport transport = NewTransport();
        await transport.PutAsync("connections", Blob("v1"), 0);

        SyncConflictException conflict = await Assert.ThrowsAsync<SyncConflictException>(
            () => transport.PutAsync("connections", Blob("v2"), 5));
        Assert.Equal(1, conflict.CurrentVersion);
    }

    // ----- Lecture tolérante -----

    [Fact]
    public async Task FichierEnEcriture_IgnorePuisReprisAuTourSuivant()
    {
        FolderSyncTransport transport = NewTransport();
        await transport.PutAsync("options", Blob("options v1"), 0);

        // Un client de fichiers télécharge encore « connections » : contenu partiel.
        string partial = Path.Combine(_folder, "connections.blob");
        File.WriteAllText(partial, "{\"version\":3,\"updatedUtc\":\"2026-01-01T00:00:00Z\",\"cont");

        IReadOnlyDictionary<string, RemoteBlobInfo> list = await transport.ListAsync();
        Assert.Single(list); // seulement « options »
        Assert.Null(await transport.GetAsync("connections"));

        // Le téléchargement se termine : le blob devient visible au tour suivant.
        await transport.PutAsync("connections", Blob("connections v3"), 0);
        list = await transport.ListAsync();
        Assert.Equal(2, list.Count);
        Assert.Equal(1, list["connections"].Version);
    }

    [Fact]
    public async Task FichierPartiel_Base64Tronque_Ignore()
    {
        FolderSyncTransport transport = NewTransport();
        File.WriteAllText(Path.Combine(_folder, "connections.blob"),
            "{\"version\":2,\"updatedUtc\":\"2026-01-01T00:00:00Z\",\"content\":\"pas-du-base64!\"}");

        Assert.Empty(await transport.ListAsync());
        Assert.Null(await transport.GetAsync("connections"));
    }

    [Fact]
    public async Task FichiersTemporairesEtParasites_Ignores()
    {
        FolderSyncTransport transport = NewTransport();
        File.WriteAllText(Path.Combine(_folder, "connections.blob." + Guid.NewGuid().ToString("N") + ".tmp"), "{}");
        File.WriteAllText(Path.Combine(_folder, ".DS_Store"), "parasite");
        File.WriteAllText(Path.Combine(_folder, "desktop.ini"), "parasite");
        File.WriteAllText(Path.Combine(_folder, "notes.txt"), "parasite");

        Assert.Empty(await transport.ListAsync());
    }

    // ----- Écriture atomique -----

    [Fact]
    public async Task EcritureAtomique_AucunTemporaireResiduel()
    {
        FolderSyncTransport transport = NewTransport();
        await transport.PutAsync("connections", Blob("v1"), 0);
        await transport.PutAsync("connections", Blob("v2"), 1);

        Assert.Empty(Directory.GetFiles(_folder, "*.tmp"));
        Assert.Single(Directory.GetFiles(_folder));
    }

    [Fact]
    public async Task DossierInexistant_ListeVidePuisCreeAEcriture()
    {
        string missing = Path.Combine(_testDir, "dossier-inexistant");
        FolderSyncTransport transport = new(missing);

        Assert.Empty(await transport.ListAsync());

        await transport.PutAsync("connections", Blob("v1"), 0);
        Assert.True(File.Exists(Path.Combine(missing, "connections.blob")));
    }

    // ----- Noms de blobs -----

    [Theory]
    [InlineData("invalide/chemin")]
    [InlineData("../evil")]
    [InlineData("UPPER")]
    [InlineData("")]
    public async Task NomInvalide_Refuse(string name)
    {
        FolderSyncTransport transport = NewTransport();
        await Assert.ThrowsAsync<ArgumentException>(() => transport.PutAsync(name, Blob("x"), 0));
        Assert.Null(await transport.GetAsync(name));
    }

    // ----- Dossier partagé = distant différent -----

    [Fact]
    public void StateKey_DistingueLesDossiers()
    {
        FolderSyncTransport first = new(Path.Combine(_testDir, "dossier-a"));
        FolderSyncTransport second = new(Path.Combine(_testDir, "dossier-b"));
        FolderSyncTransport same = new(Path.Combine(_testDir, "dossier-a"));

        Assert.NotEqual(first.StateKey, second.StateKey);
        Assert.Equal(first.StateKey, same.StateKey);
        Assert.StartsWith("folder:", first.StateKey);
    }
}
