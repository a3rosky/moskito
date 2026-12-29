using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Détection de la CLI bw : surcharge MOSKITO_BW_PATH, tolérance aux chemins
/// invalides. Aucun appel réseau ni processus — simple sondage de fichiers.
/// </summary>
public class BitwardenCliDetectionTests : IDisposable
{
    private readonly string _testDir;
    private readonly string? _originalOverride;

    public BitwardenCliDetectionTests()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-bw-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(_testDir);
        _originalOverride = Environment.GetEnvironmentVariable(BitwardenVaultService.PathOverrideVariable);
    }

    public void Dispose()
    {
        Environment.SetEnvironmentVariable(BitwardenVaultService.PathOverrideVariable, _originalOverride);
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    [Fact]
    public void DetectCliPath_OverridePointsToExistingFile_UsesOverride()
    {
        string fakeCli = Path.Combine(_testDir, "bw");
        File.WriteAllText(fakeCli, "#!/bin/sh\nexit 0\n");   // binaire factice de démonstration

        Environment.SetEnvironmentVariable(BitwardenVaultService.PathOverrideVariable, fakeCli);

        Assert.Equal(fakeCli, BitwardenVaultService.DetectCliPath());
    }

    [Fact]
    public void DetectCliPath_OverridePointsToMissingFile_IgnoresOverride()
    {
        string missingCli = Path.Combine(_testDir, "bw-absent");
        Environment.SetEnvironmentVariable(BitwardenVaultService.PathOverrideVariable, missingCli);

        // La surcharge est ignorée : la recherche standard reprend (PATH, emplacements
        // courants) et ne peut de toute façon pas retomber sur le chemin invalide.
        Assert.NotEqual(missingCli, BitwardenVaultService.DetectCliPath());
    }

    [Fact]
    public void DetectCliPath_WithoutOverride_DoesNotThrow()
    {
        Environment.SetEnvironmentVariable(BitwardenVaultService.PathOverrideVariable, null);

        // Selon la machine, la CLI peut exister ou non : l'important est de renvoyer
        // null ou un fichier présent, sans exception.
        string? detected = BitwardenVaultService.DetectCliPath();
        if (detected != null) Assert.True(File.Exists(detected));
    }
}
