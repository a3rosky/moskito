using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Test de connexion structuré du coffre tierce : CLI présente ? version ?
/// serveur atteignable ? session ouverte/verrouillée ? compte connecté ?
/// Entièrement simulé (pas de vraie CLI ni de réseau) — données fictives.
/// </summary>
public class BitwardenConnectionReportTests
{
    private readonly FakeBwCliRunner _runner = new();
    private readonly FakeBwServerProbe _probe = new();
    private readonly FakeBitwardenConfigStore _store = new();

    private BitwardenVaultService Service(string cliPath = "/opt/demo/bin/bw") =>
        new(runner: _runner, probe: _probe, configStore: _store, cliLocator: () => cliPath);

    [Fact]
    public async Task TestConnectionAsync_CliMissing_ReportsNotInstalled()
    {
        BitwardenVaultService service = new(
            runner: _runner, probe: _probe, configStore: _store, cliLocator: () => null);

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.False(report.CliFound);
        Assert.Equal(BitwardenVaultState.NotInstalled, report.State);
        Assert.False(report.IsReady);
        Assert.Empty(_runner.Calls);
        Assert.NotEmpty(report.Messages);
    }

    [Fact]
    public async Task TestConnectionAsync_UnlockedWithReachableServer_ReportsReady()
    {
        _runner.Handler = args => args[0] switch
        {
            "--version" => new BitwardenCliResult(0, "2026.10.1", ""),
            _ => new BitwardenCliResult(0, BwTestOutput.Status(
                "unlocked", "https://vault.demo.example", "user-demo@demo.example"), "")
        };
        _probe.Handler = _ => true;
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.True(report.CliFound);
        Assert.Equal("2026.10.1", report.CliVersion);
        Assert.Equal("https://vault.demo.example", report.ServerUrl);
        Assert.True(report.ServerConfigured);
        Assert.True(report.ServerReachable);
        Assert.Equal(BitwardenVaultState.Unlocked, report.State);
        Assert.True(report.AccountConnected);
        Assert.False(report.VaultLocked);
        Assert.True(report.IsReady);
        Assert.Equal("user-demo@demo.example", report.AccountEmail);
        Assert.Contains(report.Messages, m => m.Contains("déverrouillé"));
    }

    [Fact]
    public async Task TestConnectionAsync_LockedVault_ReportsOpenSessionButLocked()
    {
        _runner.Handler = args => args[0] switch
        {
            "--version" => new BitwardenCliResult(0, "2026.10.1", ""),
            _ => new BitwardenCliResult(0, BwTestOutput.Status(
                "locked", "https://vault.demo.example", "user-demo@demo.example"), "")
        };
        _probe.Handler = _ => true;
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.Equal(BitwardenVaultState.Locked, report.State);
        Assert.True(report.AccountConnected);
        Assert.True(report.VaultLocked);
        Assert.False(report.IsReady);
        Assert.Contains(report.Messages, m => m.Contains("verrouillé"));
    }

    [Fact]
    public async Task TestConnectionAsync_NotLoggedIn_ReportsNoAccountAndSkipsProbe()
    {
        _runner.Handler = args => args[0] switch
        {
            "--version" => new BitwardenCliResult(0, "2026.10.1", ""),
            _ => new BitwardenCliResult(0, BwTestOutput.Status("unauthenticated"), "")
        };
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.Equal(BitwardenVaultState.NotLoggedIn, report.State);
        Assert.False(report.AccountConnected);
        Assert.False(report.ServerConfigured);
        Assert.Null(report.ServerReachable);
        Assert.Empty(_probe.ProbedUrls);
        Assert.Contains(report.Messages, m => m.Contains("bw login"));
    }

    [Fact]
    public async Task TestConnectionAsync_UnreachableServer_ReportsFailure()
    {
        _runner.Handler = args => args[0] switch
        {
            "--version" => new BitwardenCliResult(0, "2026.10.1", ""),
            _ => new BitwardenCliResult(0, BwTestOutput.Status(
                "unlocked", "https://vault.demo.example", "user-demo@demo.example"), "")
        };
        _probe.Handler = _ => false;
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.False(report.ServerReachable);
        Assert.Equal("https://vault.demo.example", _probe.ProbedUrls.Single());
        Assert.Contains(report.Messages, m => m.Contains("injoignable"));
    }

    [Fact]
    public async Task TestConnectionAsync_StatusFails_ReportsUndeterminedState()
    {
        _runner.Handler = args => args[0] switch
        {
            "--version" => new BitwardenCliResult(0, "2026.10.1", ""),
            _ => new BitwardenCliResult(1, "", "bw : erreur interne de démonstration.")
        };
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        Assert.True(report.CliFound);
        Assert.Null(report.State);
        Assert.False(report.AccountConnected);
        Assert.False(report.IsReady);
        Assert.Contains(report.Messages, m => m.Contains("non déterminé"));
    }

    [Fact]
    public async Task TestConnectionAsync_UsesPersistedServerWhenStatusUnavailable()
    {
        _store.Stored = "https://vault.demo.example";
        _runner.Handler = _ => new BitwardenCliResult(1, "", "bw : indisponible.");
        BitwardenVaultService service = Service();

        BitwardenConnectionReport report = await service.TestConnectionAsync();

        // L'URL persistée sert de repli, et le serveur reste testable.
        Assert.Equal("https://vault.demo.example", report.ServerUrl);
        Assert.True(report.ServerReachable);
        Assert.Contains("https://vault.demo.example", _probe.ProbedUrls.Single());
    }
}
