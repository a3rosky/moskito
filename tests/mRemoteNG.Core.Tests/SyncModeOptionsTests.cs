using Moskito.Sync;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Options de synchronisation : mode (Off | Server | Folder), dossier partagé,
/// persistance JSON rétrocompatible — un ancien options.json sans « syncMode »
/// continue de synchroniser via le serveur comme avant. Fixtures fictives.
/// </summary>
public class SyncModeOptionsTests
{
    [Fact]
    public void AncienFormat_SyncEnabled_DeriveEnModeServeur()
    {
        AppOptions options = new() { SyncEnabled = true };
        Assert.Equal(SyncMode.Server, options.EffectiveSyncMode);
    }

    [Fact]
    public void SansConfiguration_ModeDesactive()
    {
        Assert.Equal(SyncMode.Off, new AppOptions().EffectiveSyncMode);
    }

    [Fact]
    public void ModeExplicite_LemporteSurLesAnciennesOptions()
    {
        AppOptions options = new() { SyncEnabled = true, SyncMode = SyncMode.Folder };
        Assert.Equal(SyncMode.Folder, options.EffectiveSyncMode);

        options.SyncMode = SyncMode.Off;
        Assert.Equal(SyncMode.Off, options.EffectiveSyncMode);
    }

    [Fact]
    public void PersistanceJson_ModesMultiples_AllerRetour()
    {
        AppOptions options = new() { SyncMode = SyncMode.Folder, SyncFolder = "/demo/partage" };
        string json = options.ToJson();

        // Les modes sont stockés en toutes lettres (fichier lisible).
        Assert.Contains("\"Folder\"", json);

        AppOptions restaure = new();
        restaure.RestoreFrom(json);
        Assert.Equal(SyncMode.Folder, restaure.SyncMode);
        Assert.Equal("/demo/partage", restaure.SyncFolder);
    }

    [Fact]
    public void PersistanceJson_AncienFormat_SansSyncMode_LuSansErreur()
    {
        AppOptions restaure = new();
        restaure.RestoreFrom("{\"SyncEnabled\":true,\"SyncServerUrl\":\"http://127.0.0.1:5210\"}");

        Assert.Null(restaure.SyncMode);
        Assert.Equal(SyncMode.Server, restaure.EffectiveSyncMode);
    }
}
