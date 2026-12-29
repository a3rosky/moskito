namespace Moskito.Services.Bitwarden;

/// <summary>
/// Persistance de la configuration du coffre tierce (URL du serveur). Isolée
/// derrière une interface : les tests n'écrivent jamais dans le vrai fichier
/// d'options, l'application lit et écrit <see cref="AppOptions"/>.
/// </summary>
public interface IBitwardenConfigStore
{
    /// <summary>URL du serveur mémorisée (null = jamais configurée / Bitwarden cloud).</summary>
    string? GetServerUrl();

    /// <summary>Mémorise l'URL du serveur (null pour réinitialiser au cloud par défaut).</summary>
    void SetServerUrl(string? url);
}

/// <summary>
/// Persistance réelle : la propriété <c>BwServerUrl</c> des options de
/// l'application, sauvegardée immédiatement dans <c>options.json</c>.
/// </summary>
public sealed class AppOptionsBitwardenConfigStore : IBitwardenConfigStore
{
    public string? GetServerUrl() =>
        string.IsNullOrEmpty(AppOptions.Current.BwServerUrl) ? null : AppOptions.Current.BwServerUrl;

    public void SetServerUrl(string? url)
    {
        AppOptions.Current.BwServerUrl = url ?? string.Empty;
        AppOptions.Current.Save();
    }
}
