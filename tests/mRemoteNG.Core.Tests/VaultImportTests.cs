using Moskito.Security;
using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Import d'identifiants du coffre tierce vers le coffre intégré : nommage
/// « bw:&lt;nom&gt; », doublons, écrasement, synchronisation en masse (chaque
/// import explicite, jamais automatique). Source tierce simulée — données
/// fictives uniquement (user-demo, demo.example, D3mo-P@ss).
/// Même collection que <see cref="VaultServiceTests"/> : le chemin statique du
/// coffre est redirigé, les deux classes ne doivent pas s'exécuter en parallèle.
/// </summary>
[Collection("VaultService")]
public class VaultImportTests : IDisposable
{
    private readonly string _testDir;
    private readonly string _originalPath;

    public VaultImportTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-vault-import-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
        _originalPath = VaultService.VaultPath;
        VaultService.VaultPath = Path.Combine(_testDir, "vault.enc");
    }

    public void Dispose()
    {
        VaultService.VaultPath = _originalPath;
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    private static VaultService NewUnlockedVault()
    {
        VaultService vault = new();
        vault.Create("D3mo-P@ss");
        return vault;
    }

    private static BitwardenCredential Credential(
        string name = "Serveur démo", string username = "user-demo",
        string password = "D3mo-P@ss", string domain = "demo.example",
        string itemRef = "bw:0123456789abcdef0123456789abcdef") =>
        new(username, password, domain, itemRef, name);

    // ----- ImportFrom -----

    [Fact]
    public void ImportFrom_NewItem_ImportsWithBwPrefixedName()
    {
        VaultService vault = NewUnlockedVault();

        VaultImportResult result = vault.ImportFrom(Credential(), overwrite: false);

        Assert.Equal(VaultImportResult.Imported, result);
        VaultItem item = vault.Get("bw:Serveur démo");
        Assert.NotNull(item);
        Assert.Equal("user-demo", item.Username);
        Assert.Equal("D3mo-P@ss", item.Password);
        Assert.Equal("demo.example", item.Domain);
        Assert.Contains("Bitwarden", item.Description);
        Assert.Contains("bw:0123456789abcdef0123456789abcdef", item.Description);
    }

    [Fact]
    public void ImportFrom_DuplicateWithoutOverwrite_SkipsAndKeepsExisting()
    {
        VaultService vault = NewUnlockedVault();
        vault.ImportFrom(Credential(password: "ancien-mdp"), overwrite: false);

        VaultImportResult result = vault.ImportFrom(Credential(password: "nouveau-mdp"), overwrite: false);

        Assert.Equal(VaultImportResult.SkippedExisting, result);
        Assert.Equal("ancien-mdp", vault.Get("bw:Serveur démo").Password);
    }

    [Fact]
    public void ImportFrom_DuplicateWithOverwrite_ReplacesExisting()
    {
        VaultService vault = NewUnlockedVault();
        vault.ImportFrom(Credential(password: "ancien-mdp"), overwrite: false);

        VaultImportResult result = vault.ImportFrom(Credential(password: "nouveau-mdp"), overwrite: true);

        Assert.Equal(VaultImportResult.Updated, result);
        Assert.Equal("nouveau-mdp", vault.Get("bw:Serveur démo").Password);
    }

    [Fact]
    public void ImportFrom_LockedVault_Throws()
    {
        VaultService vault = new();   // jamais déverrouillé

        Assert.Throws<VaultException>(() => vault.ImportFrom(Credential(), overwrite: false));
    }

    [Fact]
    public void ImportFrom_NamelessCredential_FallsBackToItemRefTarget()
    {
        VaultService vault = NewUnlockedVault();

        vault.ImportFrom(Credential(name: ""), overwrite: false);

        Assert.NotNull(vault.Get("bw:0123456789abcdef0123456789abcdef"));
    }

    [Fact]
    public void ImportFrom_WithoutAnyName_Throws()
    {
        VaultService vault = NewUnlockedVault();
        BitwardenCredential credential = new("", "D3mo-P@ss", "demo.example", "bw:");

        Assert.Throws<VaultException>(() => vault.ImportFrom(credential, overwrite: false));
    }

    // ----- SyncAllFromAsync -----

    private static FakeVaultSource SourceWith(params BitwardenItemDetail[] details)
    {
        FakeVaultSource source = new();
        foreach (BitwardenItemDetail detail in details)
        {
            source.Items.Add(new BitwardenListItem(detail.Id, detail.Name, detail.Username, detail.Uri, "Démo"));
            source.Details[detail.Id] = detail;
        }
        return source;
    }

    private static BitwardenItemDetail Detail(string id, string name) =>
        new(id, name, "user-demo", "D3mo-P@ss", "demo.example", "https://demo.example", "");

    [Fact]
    public async Task SyncAllFromAsync_NewAndExistingItems_CountsEachOutcome()
    {
        VaultService vault = NewUnlockedVault();
        vault.ImportFrom(Credential(name: "Serveur B"), overwrite: false);   // déjà présent
        FakeVaultSource source = SourceWith(
            Detail("0123456789abcdef0123456789abcdef", "Serveur A"),
            Detail("fedcba9876543210fedcba9876543210", "Serveur B"));
        RecordingProgress progress = new();

        VaultSyncReport report = await vault.SyncAllFromAsync(source, overwrite: false, progress);

        Assert.Equal(1, report.Imported);
        Assert.Equal(0, report.Updated);
        Assert.Equal(1, report.Skipped);
        Assert.Equal(0, report.Failed);
        Assert.NotNull(vault.Get("bw:Serveur A"));
        Assert.NotNull(vault.Get("bw:Serveur B"));
        Assert.Equal(2, source.GetCalls);
        // Un message par item, plus un résumé final — chaque import reste explicite.
        Assert.Equal(3, report.Messages.Count);
        Assert.NotEmpty(progress.Lines);
    }

    [Fact]
    public async Task SyncAllFromAsync_WithOverwrite_UpdatesExistingItems()
    {
        VaultService vault = NewUnlockedVault();
        vault.Put(new VaultItem { Name = "bw:Serveur B", Username = "user-demo", Password = "ancien-mdp" });
        FakeVaultSource source = SourceWith(Detail("fedcba9876543210fedcba9876543210", "Serveur B"));

        VaultSyncReport report = await vault.SyncAllFromAsync(source, overwrite: true);

        Assert.Equal(0, report.Imported);
        Assert.Equal(1, report.Updated);
        Assert.Equal("D3mo-P@ss", vault.Get("bw:Serveur B").Password);
    }

    [Fact]
    public async Task SyncAllFromAsync_ItemFailure_ContinuesAndCountsFailure()
    {
        VaultService vault = NewUnlockedVault();
        FakeVaultSource source = SourceWith(Detail("0123456789abcdef0123456789abcdef", "Serveur A"));
        // Item listé mais illisible : l'import isolé échoue sans interrompre la passe.
        source.Items.Add(new BitwardenListItem(
            "fedcba9876543210fedcba9876543210", "Serveur C", "user-demo", "https://demo.example", "Démo"));

        VaultSyncReport report = await vault.SyncAllFromAsync(source, overwrite: false);

        Assert.Equal(1, report.Imported);
        Assert.Equal(1, report.Failed);
        Assert.NotNull(vault.Get("bw:Serveur A"));
        Assert.Contains(report.Messages, m => m.Contains("Serveur C"));
    }

    [Fact]
    public async Task SyncAllFromAsync_LockedVault_ThrowsBeforeListing()
    {
        VaultService vault = new();
        FakeVaultSource source = SourceWith(Detail("0123456789abcdef0123456789abcdef", "Serveur A"));

        await Assert.ThrowsAsync<VaultException>(() => vault.SyncAllFromAsync(source, overwrite: false));

        Assert.Equal(0, source.ListCalls);
    }

    [Fact]
    public async Task SyncAllFromAsync_EmptySource_ReportsSummaryOnly()
    {
        VaultService vault = NewUnlockedVault();
        FakeVaultSource source = new();

        VaultSyncReport report = await vault.SyncAllFromAsync(source, overwrite: false);

        Assert.Equal(0, report.Imported + report.Updated + report.Skipped + report.Failed);
        Assert.Single(report.Messages);   // uniquement le résumé
    }
}
