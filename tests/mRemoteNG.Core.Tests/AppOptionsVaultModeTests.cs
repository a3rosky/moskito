using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Options liées au mode de coffre : <c>VaultMode</c> (intégré par défaut) et
/// <c>BwServerUrl</c> (serveur du coffre tierce). Sérialisation en texte et
/// restauration par instantané (bouton Annuler de Paramètres).
/// Aucun fichier réel n'est touché : uniquement des instances en mémoire.
/// </summary>
public class AppOptionsVaultModeTests
{
    [Fact]
    public void Defaults_AreIntegratedVaultAndEmptyServer()
    {
        AppOptions options = new();

        Assert.Equal(VaultMode.Integrated, options.VaultMode);
        Assert.Equal(string.Empty, options.BwServerUrl);
    }

    [Fact]
    public void ToJson_SerializesVaultModeAsText()
    {
        AppOptions options = new() { VaultMode = VaultMode.ThirdParty };

        string json = options.ToJson();

        Assert.Contains("ThirdParty", json);
        Assert.DoesNotContain("\"VaultMode\": 1", json);
    }

    [Fact]
    public void ToJson_RoundtripsVaultModeAndServerUrl()
    {
        AppOptions options = new()
        {
            VaultMode = VaultMode.ThirdParty,
            BwServerUrl = "https://vault.demo.example"
        };

        AppOptions restored = new();
        restored.RestoreFrom(options.ToJson());

        Assert.Equal(VaultMode.ThirdParty, restored.VaultMode);
        Assert.Equal("https://vault.demo.example", restored.BwServerUrl);
    }

    [Fact]
    public void RestoreFrom_KeepsOtherSettingsConsistent()
    {
        AppOptions snapshot = new()
        {
            VaultMode = VaultMode.ThirdParty,
            BwServerUrl = "https://vault.demo.example",
            Theme = "Sombre"
        };

        AppOptions current = new();
        current.RestoreFrom(snapshot.ToJson());

        Assert.Equal("Sombre", current.Theme);
        Assert.Equal(VaultMode.ThirdParty, current.VaultMode);
    }

    [Fact]
    public void RestoreFrom_InvalidJson_KeepsCurrentValues()
    {
        AppOptions options = new() { VaultMode = VaultMode.ThirdParty };

        options.RestoreFrom("ceci n'est pas du JSON");

        Assert.Equal(VaultMode.ThirdParty, options.VaultMode);
    }
}
