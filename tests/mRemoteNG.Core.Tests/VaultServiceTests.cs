using Moskito.Security;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Coffre à mots de passe : chiffrement au repos, verrouillage, mauvais mot
/// de passe maître, CRUD — le contenu ne doit jamais être lisible en clair.
/// Même collection que <see cref="VaultImportTests"/> : le chemin statique du
/// coffre est redirigé, les deux classes ne doivent pas s'exécuter en parallèle.
/// </summary>
[Collection("VaultService")]
public class VaultServiceTests : IDisposable
{
    private readonly string _testDir;
    private readonly string _originalPath;

    public VaultServiceTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-vault-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
        _originalPath = VaultService.VaultPath;
        // Redirige le chemin du coffre vers le répertoire de test.
        VaultService.VaultPath = Path.Combine(_testDir, "vault.enc");
    }

    public void Dispose()
    {
        VaultService.VaultPath = _originalPath;
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    private static VaultService NewVault() => new();

    [Fact]
    public void CreateSaveLockUnlock_RoundtripsItems()
    {
        VaultService vault = NewVault();
        vault.Create("maitre-1");
        vault.Put(new VaultItem { Name = "admin-srv", Username = "root", Password = "s3cret!", Domain = "LAB" });

        vault.Lock();
        Assert.False(vault.IsUnlocked);

        vault.Unlock("maitre-1");
        Assert.True(vault.IsUnlocked);
        VaultItem item = vault.Get("admin-srv")!;
        Assert.Equal("root", item.Username);
        Assert.Equal("s3cret!", item.Password);
        Assert.Equal("LAB", item.Domain);
    }

    [Fact]
    public void WrongMasterPassword_ThrowsAndStaysLocked()
    {
        VaultService vault = NewVault();
        vault.Create("bon-mdp");
        vault.Put(new VaultItem { Name = "x", Username = "u", Password = "p" });
        vault.Lock();

        VaultService reopened = NewVault();
        Assert.Throws<VaultException>(() => reopened.Unlock("mauvais"));
        Assert.False(reopened.IsUnlocked);
    }

    [Fact]
    public void VaultFile_IsNeverStoredInClear()
    {
        VaultService vault = NewVault();
        vault.Create("maitre-1");
        vault.Put(new VaultItem { Name = "compte", Username = "alice", Password = "motdepasse-ultra-secret-42" });
        vault.Lock();

        string raw = File.ReadAllText(VaultService.VaultPath);
        Assert.DoesNotContain("motdepasse-ultra-secret-42", raw);
        Assert.DoesNotContain("alice", raw);
    }

    [Fact]
    public void CRUD_WorksByName()
    {
        VaultService vault = NewVault();
        vault.Create("mdp");
        vault.Put(new VaultItem { Name = "a", Username = "u1" });
        vault.Put(new VaultItem { Name = "b", Username = "u2" });
        vault.Put(new VaultItem { Name = "A", Username = "u1-modifie" }); // remplace "a" (insensible casse)

        Assert.Equal(2, vault.Items.Count);
        Assert.Equal("u1-modifie", vault.Get("a")!.Username);

        vault.Remove("b");
        Assert.Single(vault.Items);
        Assert.Null(vault.Get("b"));
    }

    [Fact]
    public void CreateTwice_Throws()
    {
        VaultService vault = NewVault();
        vault.Create("mdp");
        Assert.Throws<VaultException>(() => vault.Create("autre"));
    }

    [Fact]
    public void CrudWithoutUnlock_Throws()
    {
        VaultService vault = NewVault();
        Assert.Throws<VaultException>(() => vault.Put(new VaultItem { Name = "x" }));
        Assert.Throws<VaultException>(() => vault.Names().ToList());
    }
}
