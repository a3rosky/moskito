using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Installation automatique des pré-requis (CLI bw) : chemins d'installation,
/// noms d'assets et URL des releases officielles, garde-fou de source, sommes
/// SHA-256 publiées, et déroulé de EnsureCliInstalledAsync. Aucun téléchargement
/// ni élévation de privilèges en test (installateur simulé).
/// </summary>
public class BitwardenInstallTests
{
    // ----- Noms d'assets et URL officielles (purs) -----

    [Theory]
    [InlineData("linux", "x64", "2026.10.1", "bw-linux-2026.10.1.zip")]
    [InlineData("linux", "arm64", "2026.10.1", "bw-linux-arm64-2026.10.1.zip")]
    [InlineData("macos", "x64", "2026.10.1", "bw-macos-2026.10.1.zip")]
    [InlineData("macos", "arm64", "2026.10.1", "bw-macos-arm64-2026.10.1.zip")]
    [InlineData("windows", "x64", "2026.10.1", "bw-windows-2026.10.1.zip")]
    [InlineData("windows", "arm64", "2026.10.1", "bw-windows-2026.10.1.zip")]   // émulation x64
    public void BuildAssetName_KnownPlatforms_ReturnsOfficialAsset(
        string platform, string architecture, string version, string expected)
    {
        Assert.Equal(expected, GitHubBitwardenCliInstaller.BuildAssetName(platform, architecture, version));
    }

    [Fact]
    public void BuildAssetName_UnsupportedPlatform_Throws()
    {
        Assert.Throws<NotSupportedException>(
            () => GitHubBitwardenCliInstaller.BuildAssetName("bsd", "x64", "2026.10.1"));
    }

    [Fact]
    public void BuildDownloadUrl_PointsToOfficialClientsRelease()
    {
        string url = GitHubBitwardenCliInstaller.BuildDownloadUrl("2026.10.1", "bw-linux-2026.10.1.zip");

        Assert.Equal(
            "https://github.com/bitwarden/clients/releases/download/cli-v2026.10.1/bw-linux-2026.10.1.zip",
            url);
        Assert.True(GitHubBitwardenCliInstaller.IsOfficialSource(url));
    }

    [Theory]
    [InlineData("https://github.com/bitwarden/clients/releases/download/cli-v2026.10.1/bw-windows-2026.10.1.zip", true)]
    [InlineData("https://api.github.com/repos/bitwarden/clients/releases?per_page=30", true)]
    [InlineData("https://evil.demo.example/bw-linux-2026.10.1.zip", false)]
    [InlineData("http://github.com/bitwarden/clients/releases/download/cli-v2026.10.1/bw-linux-2026.10.1.zip", false)]
    [InlineData("https://github.com/autre-depot/clients/releases/download/cli-v1/bw.zip", false)]
    [InlineData("https://github.com/bitwarden/clients/archive/refs/tags/cli-v1.zip", false)]
    [InlineData("pas une url", false)]
    public void IsOfficialSource_OnlyAcceptsOfficialClientsReleases(string url, bool expected)
    {
        Assert.Equal(expected, GitHubBitwardenCliInstaller.IsOfficialSource(url));
    }

    // ----- Chemins d'installation (purs, toutes plateformes) -----

    [Fact]
    public void InstallDirectory_Windows_UsesLocalAppData()
    {
        string directory = GitHubBitwardenCliInstaller.InstallDirectory(
            "windows", "/home/demo/AppData/Local", "/home/demo");

        Assert.Equal(Path.Combine("/home/demo/AppData/Local", "Moskito", "bin"), directory);
    }

    [Theory]
    [InlineData("linux")]
    [InlineData("macos")]
    public void InstallDirectory_Unix_UsesLocalBin(string platform)
    {
        string directory = GitHubBitwardenCliInstaller.InstallDirectory(platform, "/home/demo/AppData", "/home/demo");

        Assert.Equal(Path.Combine("/home/demo", ".local", "bin"), directory);
    }

    [Theory]
    [InlineData("windows", "bw.exe")]
    [InlineData("linux", "bw")]
    [InlineData("macos", "bw")]
    public void ExecutableName_DependsOnPlatform(string platform, string expected)
    {
        Assert.Equal(expected, GitHubBitwardenCliInstaller.ExecutableName(platform));
    }

    // ----- Sommes SHA-256 publiées -----

    [Fact]
    public void ParsePublishedChecksum_MatchingEntry_ReturnsLowercaseHash()
    {
        string hash = new string('A', 64);
        string content = hash + "  bw-linux-2026.10.1.zip\n" + new string('b', 64) + "  bw-windows-2026.10.1.zip\n";

        string parsed = GitHubBitwardenCliInstaller.ParsePublishedChecksum(content, "bw-linux-2026.10.1.zip");

        Assert.Equal(new string('a', 64), parsed);
    }

    [Fact]
    public void ParsePublishedChecksum_StarPrefixedEntry_Matches()
    {
        string content = new string('c', 64) + " *bw-macos-2026.10.1.zip\n";

        Assert.Equal(new string('c', 64),
            GitHubBitwardenCliInstaller.ParsePublishedChecksum(content, "bw-macos-2026.10.1.zip"));
    }

    [Fact]
    public void ParsePublishedChecksum_NoMatchingEntry_ReturnsNull()
    {
        string content = new string('d', 64) + "  autre-fichier.zip\n";

        Assert.Null(GitHubBitwardenCliInstaller.ParsePublishedChecksum(content, "bw-linux-2026.10.1.zip"));
    }

    [Fact]
    public void ParsePublishedChecksum_Garbage_ReturnsNull()
    {
        Assert.Null(GitHubBitwardenCliInstaller.ParsePublishedChecksum("rien d'exploitable", "bw.zip"));
    }

    // ----- Déroulé de EnsureCliInstalledAsync -----

    [Fact]
    public async Task EnsureCliInstalledAsync_AlreadyInstalled_SkipsInstaller()
    {
        FakeBwInstaller installer = new();
        BitwardenVaultService service = new(
            installer: installer, cliLocator: () => "/opt/demo/bin/bw");

        BitwardenInstallResult result = await service.EnsureCliInstalledAsync();

        Assert.True(result.Success);
        Assert.True(result.AlreadyInstalled);
        Assert.Equal("/opt/demo/bin/bw", result.CliPath);
        Assert.Equal(0, installer.Calls);
    }

    [Fact]
    public async Task EnsureCliInstalledAsync_Missing_UsesInstallerAndRedetects()
    {
        string detected = null;
        FakeBwInstaller installer = new()
        {
            Handler = (_, _) =>
            {
                detected = "/home/demo/.local/bin/bw";   // résultat simulé de l'installation
                return Task.FromResult(new BitwardenInstallResult(
                    true, false, detected, "téléchargement officiel", ["Archive téléchargée."], []));
            }
        };
        BitwardenVaultService service = new(installer: installer, cliLocator: () => detected);
        RecordingProgress progress = new();

        BitwardenInstallResult result = await service.EnsureCliInstalledAsync(progress);

        Assert.Equal(1, installer.Calls);
        Assert.True(result.Success);
        Assert.False(result.AlreadyInstalled);
        Assert.Equal("/home/demo/.local/bin/bw", result.CliPath);
        Assert.NotEmpty(progress.Lines);
    }

    [Fact]
    public async Task EnsureCliInstalledAsync_InstallerFails_ReportsManualInstructions()
    {
        FakeBwInstaller installer = new();   // échec par défaut, avec instructions manuelles
        BitwardenVaultService service = new(installer: installer, cliLocator: () => null);

        BitwardenInstallResult result = await service.EnsureCliInstalledAsync();

        Assert.False(result.Success);
        Assert.Null(result.CliPath);
        Assert.NotEmpty(result.ManualInstructions);
        Assert.Contains(result.Steps, s => s.Contains("PATH"));
    }

    [Fact]
    public void ManualInstructions_MentionOverrideVariableAndOfficialSource()
    {
        IReadOnlyList<string> instructions = GitHubBitwardenCliInstaller.ManualInstructions();

        Assert.Contains(instructions, line => line.Contains("MOSKITO_BW_PATH"));
        Assert.Contains(instructions, line => line.Contains("github.com/bitwarden/clients"));
    }

    [Fact]
    public void CurrentPlatform_IsOneOfTheSupportedValues()
    {
        Assert.Contains(GitHubBitwardenCliInstaller.CurrentPlatform(),
            new[] { "linux", "macos", "windows" });
    }
}
