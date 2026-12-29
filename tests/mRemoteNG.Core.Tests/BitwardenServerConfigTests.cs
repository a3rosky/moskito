using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Configuration du serveur du coffre tierce : normalisation/validité des URL,
/// commande « bw config server », persistance dans les options. Aucune vraie CLI :
/// l'exécution est simulée, la persistance aussi (données fictives uniquement).
/// </summary>
public class BitwardenServerConfigTests
{
    private readonly FakeBwCliRunner _runner = new();
    private readonly FakeBitwardenConfigStore _store = new();

    private BitwardenVaultService Service(string cliPath = "/opt/demo/bin/bw") =>
        new(runner: _runner, configStore: _store, cliLocator: () => cliPath);

    // ----- Normalisation / validation des URL -----

    [Theory]
    [InlineData("https://vault.demo.example", "https://vault.demo.example")]
    [InlineData("http://127.0.0.1:5210", "http://127.0.0.1:5210")]
    [InlineData("https://vault.demo.example/", "https://vault.demo.example/")]
    [InlineData("  https://vault.demo.example  ", "https://vault.demo.example")]
    [InlineData("vault.demo.example", "https://vault.demo.example")]
    [InlineData("vault.demo.example:8443/coffre", "https://vault.demo.example:8443/coffre")]
    public void NormalizeServerUrl_ValidValues_ReturnsNormalized(string input, string expected)
    {
        Assert.Equal(expected, BitwardenVaultService.NormalizeServerUrl(input));
    }

    [Theory]
    [InlineData("")]
    [InlineData("   ")]
    [InlineData("pas une url")]
    [InlineData("ftp://vault.demo.example")]
    [InlineData("javascript:alert(1)")]
    [InlineData("http://")]
    [InlineData("https://")]
    [InlineData("https:///chemin-sans-hote")]
    public void NormalizeServerUrl_InvalidValues_ThrowsInvalidServerUrl(string input)
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenVaultService.NormalizeServerUrl(input));
        Assert.Equal(BitwardenErrorReason.InvalidServerUrl, ex.Reason);
    }

    // ----- SetServerAsync -----

    [Fact]
    public async Task SetServerAsync_ValidUrl_RunsBwConfigAndPersists()
    {
        BitwardenVaultService service = Service();

        string normalized = await service.SetServerAsync("vault.demo.example");

        Assert.Equal("https://vault.demo.example", normalized);
        Assert.Equal(new[] { "config", "server", "https://vault.demo.example" }, _runner.Calls.Single());
        Assert.Equal("https://vault.demo.example", _store.Stored);
    }

    [Fact]
    public async Task SetServerAsync_InvalidUrl_ThrowsAndTouchesNeitherCliNorStore()
    {
        BitwardenVaultService service = Service();

        await Assert.ThrowsAsync<BitwardenVaultException>(() => service.SetServerAsync("ftp://vault.demo.example"));

        Assert.Empty(_runner.Calls);
        Assert.Null(_store.Stored);
    }

    [Fact]
    public async Task SetServerAsync_CliFailure_ThrowsCommandFailedAndDoesNotPersist()
    {
        _runner.Handler = _ => new BitwardenCliResult(1, "", "Erreur de configuration.");
        BitwardenVaultService service = Service();

        BitwardenVaultException ex = await Assert.ThrowsAsync<BitwardenVaultException>(
            () => service.SetServerAsync("https://vault.demo.example"));

        Assert.Equal(BitwardenErrorReason.CommandFailed, ex.Reason);
        Assert.Null(_store.Stored);
    }

    [Fact]
    public async Task SetServerAsync_CliMissing_ThrowsCliNotFound()
    {
        BitwardenVaultService service = new(runner: _runner, configStore: _store, cliLocator: () => null);

        BitwardenVaultException ex = await Assert.ThrowsAsync<BitwardenVaultException>(
            () => service.SetServerAsync("https://vault.demo.example"));

        Assert.Equal(BitwardenErrorReason.CliNotFound, ex.Reason);
    }

    [Fact]
    public async Task ResetServerAsync_RestoresDefaultAndClearsStoredValue()
    {
        _store.Stored = "https://vault.demo.example";
        BitwardenVaultService service = Service();

        await service.ResetServerAsync();

        Assert.Equal(new[] { "config", "server", BitwardenVaultService.DefaultServerUrl }, _runner.Calls.Single());
        Assert.Null(_store.Stored);
    }

    // ----- GetServerAsync -----

    [Fact]
    public async Task GetServerAsync_CliReportsServer_ReturnsLiveValue()
    {
        _runner.Handler = _ => new BitwardenCliResult(
            0, BwTestOutput.Status("unauthenticated", "https://vault.demo.example"), "");
        BitwardenVaultService service = Service();

        Assert.Equal("https://vault.demo.example", await service.GetServerAsync());
    }

    [Fact]
    public async Task GetServerAsync_CliReportsDefault_ReturnsEmpty()
    {
        _runner.Handler = _ => new BitwardenCliResult(0, BwTestOutput.Status("unauthenticated"), "");
        BitwardenVaultService service = Service();

        Assert.Equal(string.Empty, await service.GetServerAsync());
    }

    [Fact]
    public async Task GetServerAsync_CliMissing_ReturnsPersistedValue()
    {
        _store.Stored = "https://vault.demo.example";
        BitwardenVaultService service = new(runner: _runner, configStore: _store, cliLocator: () => null);

        Assert.Equal("https://vault.demo.example", await service.GetServerAsync());
        Assert.Empty(_runner.Calls);
    }
}
