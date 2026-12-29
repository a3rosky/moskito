using Moskito.SyncServer;
using Xunit;

namespace Moskito.SyncServer.Tests;

/// <summary>
/// Stockage par blobs du serveur de synchro : versions monotones, mécanique
/// If-Match (création, écriture conditionnelle, conflit), noms valides,
/// persistance atomique.
/// </summary>
public class BlobStoreTests : IDisposable
{
    private readonly string _testDir;

    public BlobStoreTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-blobs-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
    }

    public void Dispose()
    {
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    private BlobStore NewStore() => new(_testDir);

    [Fact]
    public void Put_Creation_LaPremiereVersionVautUn()
    {
        BlobStore store = NewStore();
        PutResult result = store.Put("connections", "v1"u8.ToArray(), 0);

        Assert.True(result.Success);
        Assert.Equal(1, result.Current!.Version);
    }

    [Fact]
    public void Put_SansCondition_VersionsMonotones()
    {
        BlobStore store = NewStore();
        store.Put("vault", "a"u8.ToArray(), null);
        PutResult second = store.Put("vault", "b"u8.ToArray(), null);
        PutResult third = store.Put("vault", "c"u8.ToArray(), null);

        Assert.Equal(2, second.Current!.Version);
        Assert.Equal(3, third.Current!.Version);
    }

    [Fact]
    public void Put_IfMatchZero_CreeSeulementSiAbsent()
    {
        BlobStore store = NewStore();
        PutResult creation = store.Put("options", "v1"u8.ToArray(), 0);
        PutResult doublon = store.Put("options", "v2"u8.ToArray(), 0);

        Assert.True(creation.Success);
        Assert.False(doublon.Success);
        Assert.Equal(1, doublon.Current!.Version); // version courante renvoyée
    }

    [Fact]
    public void Put_IfMatchExacte_EcritSeulementSiVersionCourante()
    {
        BlobStore store = NewStore();
        store.Put("connections", "v1"u8.ToArray(), 0);

        PutResult ok = store.Put("connections", "v2"u8.ToArray(), 1);
        PutResult obsolete = store.Put("connections", "v3"u8.ToArray(), 1);

        Assert.True(ok.Success);
        Assert.Equal(2, ok.Current!.Version);
        Assert.False(obsolete.Success);
        Assert.Equal(2, obsolete.Current!.Version); // la version courante est renvoyée
        Assert.Equal("v2"u8.ToArray(), store.Read("connections")!.Content); // v3 non appliquée
    }

    [Fact]
    public void Put_IfMatchSurBlobInexistant_Conflit()
    {
        BlobStore store = NewStore();
        PutResult result = store.Put("vault", "v1"u8.ToArray(), 3);

        Assert.False(result.Success);
        Assert.Null(result.Current);
        Assert.Null(store.Read("vault"));
    }

    [Fact]
    public void Read_RenvoieLeContenuBinaireEtLesMetadonnees()
    {
        BlobStore store = NewStore();
        byte[] content = [0x00, 0x01, 0xFF, 0x7F, 0x00];
        store.Put("vault", content, 0);

        BlobContent read = store.Read("vault");
        Assert.NotNull(read);
        Assert.Equal(content, read.Content);
        Assert.Equal(1, read.Info.Version);
        Assert.True(read.Info.UpdatedUtc <= DateTime.UtcNow.AddMinutes(1));
    }

    [Fact]
    public void Read_BlobInconnu_RenvoieNull()
    {
        BlobStore store = NewStore();
        Assert.Null(store.Read("inconnu"));
        Assert.Null(store.Info("inconnu"));
    }

    [Fact]
    public void List_RetourneTousLesBlobs()
    {
        BlobStore store = NewStore();
        store.Put("connections", "a"u8.ToArray(), 0);
        store.Put("vault", "b"u8.ToArray(), 0);

        IReadOnlyList<BlobInfo> list = store.List();
        Assert.Equal(2, list.Count);
        Assert.Equal(new[] { "connections", "vault" }, list.Select(b => b.Name).ToArray());
    }

    [Fact]
    public void IsValidName_RefuseLesNomsDangereux()
    {
        Assert.True(BlobStore.IsValidName("connections"));
        Assert.True(BlobStore.IsValidName("vault"));
        Assert.True(BlobStore.IsValidName("options"));
        Assert.True(BlobStore.IsValidName("a.b-c_d1"));

        Assert.False(BlobStore.IsValidName(""));
        Assert.False(BlobStore.IsValidName("../etc/passwd"));
        Assert.False(BlobStore.IsValidName("a/b"));
        Assert.False(BlobStore.IsValidName("A"));
        Assert.False(BlobStore.IsValidName("nom avec espace"));
        Assert.False(BlobStore.IsValidName(new string('x', 65)));
    }

    [Fact]
    public void Put_NomInvalide_LeveArgumentException()
    {
        BlobStore store = NewStore();
        Assert.Throws<ArgumentException>(() => store.Put("a/b", "x"u8.ToArray(), 0));
    }

    [Fact]
    public void Persistance_LesVersionsSurviventAUneNouvelleInstance()
    {
        NewStore().Put("connections", "v1"u8.ToArray(), 0);

        BlobStore reopened = NewStore();
        PutResult result = reopened.Put("connections", "v2"u8.ToArray(), 1);

        Assert.True(result.Success);
        Assert.Equal(2, result.Current!.Version);
    }
}
