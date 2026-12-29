using Moskito.Services.Bitwarden;

namespace Moskito.Tests;

/// <summary>
/// Doubles de test du coffre tierce : aucune vraie CLI <c>bw</c>, aucun réseau,
/// aucun téléchargement — les sorties sont scriptées et les appels enregistrés.
/// Données fictives uniquement (user-demo, demo.example…).
/// </summary>
internal sealed class FakeBwCliRunner : IBitwardenCliRunner
{
    /// <summary>Appels reçus, sous forme d'arguments (pour vérifier la commande lancée).</summary>
    public List<List<string>> Calls { get; } = [];

    /// <summary>Script de sortie : reçoit les arguments, retourne le résultat simulé.</summary>
    public Func<IReadOnlyList<string>, BitwardenCliResult> Handler { get; set; } =
        _ => new BitwardenCliResult(0, "", "");

    public Task<BitwardenCliResult> RunAsync(
        string cliPath,
        IReadOnlyList<string> args,
        IReadOnlyDictionary<string, string> environment,
        CancellationToken ct)
    {
        Calls.Add(args.ToList());
        return Task.FromResult(Handler(args));
    }
}

/// <summary>Sondage de serveur simulé (atteignabilité décidée par le test).</summary>
internal sealed class FakeBwServerProbe : IBitwardenServerProbe
{
    public List<string> ProbedUrls { get; } = [];
    public Func<string, bool> Handler { get; set; } = _ => true;

    public Task<bool> IsReachableAsync(string serverUrl, CancellationToken ct = default)
    {
        ProbedUrls.Add(serverUrl);
        return Task.FromResult(Handler(serverUrl));
    }
}

/// <summary>Installateur de pré-requis simulé (aucun téléchargement en test).</summary>
internal sealed class FakeBwInstaller : IBitwardenCliInstaller
{
    public int Calls { get; private set; }
    public Func<IProgress<string>, CancellationToken, Task<BitwardenInstallResult>> Handler { get; set; } =
        (_, _) => Task.FromResult(new BitwardenInstallResult(
            false, false, null, "échec", [], GitHubBitwardenCliInstaller.ManualInstructions()));

    public Task<BitwardenInstallResult> InstallAsync(IProgress<string> progress, CancellationToken ct)
    {
        Calls++;
        return Handler(progress, ct);
    }
}

/// <summary>Persistance de configuration simulée (jamais d'écriture dans options.json).</summary>
internal sealed class FakeBitwardenConfigStore : IBitwardenConfigStore
{
    public string Stored;

    public string GetServerUrl() => Stored;

    public void SetServerUrl(string url) => Stored = url;
}

/// <summary>Coffre tierce factice : items de démonstration servis un par un.</summary>
internal sealed class FakeVaultSource : IBitwardenVaultSource
{
    public List<BitwardenListItem> Items { get; } = [];
    public Dictionary<string, BitwardenItemDetail> Details { get; } = new();
    public int ListCalls { get; private set; }
    public int GetCalls { get; private set; }

    public Task<IReadOnlyList<BitwardenListItem>> ListItemsAsync(string search = null, CancellationToken ct = default)
    {
        ListCalls++;
        return Task.FromResult<IReadOnlyList<BitwardenListItem>>(Items);
    }

    public Task<BitwardenItemDetail> GetItemAsync(string idOrName, CancellationToken ct = default)
    {
        GetCalls++;
        if (!Details.TryGetValue(idOrName, out BitwardenItemDetail detail))
            throw new BitwardenVaultException(
                "Item absent du coffre de test.", BitwardenErrorReason.ItemNotFound);
        return Task.FromResult(detail);
    }
}

/// <summary>Progression capturée de façon synchrone (les tests ne dorment jamais).</summary>
internal sealed class RecordingProgress : IProgress<string>
{
    public List<string> Lines { get; } = [];

    public void Report(string value) => Lines.Add(value);
}

/// <summary>Sorties fictives de la CLI <c>bw</c> (JSON de démonstration).</summary>
internal static class BwTestOutput
{
    /// <summary>Sortie de « bw status » (serverUrl null = Bitwarden cloud par défaut).</summary>
    public static string Status(string status, string serverUrl = null, string userEmail = null) =>
        "{" +
        "\"serverUrl\":" + (serverUrl == null ? "null" : "\"" + serverUrl + "\"") + "," +
        "\"lastSync\":\"2026-01-01T00:00:00.000Z\"," +
        "\"userEmail\":\"" + (userEmail ?? "") + "\"," +
        "\"userId\":\"00000000-0000-0000-0000-000000000000\"," +
        "\"status\":\"" + status + "\"" +
        "}";

    /// <summary>Sortie de « bw get item » (item de connexion de démonstration).</summary>
    public static string Item(string id, string name, string username, string password, string domain = "") =>
        "{" +
        "\"id\":\"" + id + "\"," +
        "\"name\":\"" + name + "\"," +
        "\"login\":{" +
        "\"username\":\"" + username + "\"," +
        "\"password\":\"" + password + "\"," +
        "\"uris\":[{\"uri\":\"https://" + domain + "\"}]" +
        "}," +
        "\"fields\":[{\"name\":\"domain\",\"value\":\"" + domain + "\"}]" +
        "}";
}
