using Newtonsoft.Json;
using Newtonsoft.Json.Linq;

namespace Moskito.Services.Bitwarden;

/// <summary>
/// Analyse les sorties JSON de la CLI <c>bw</c> (<c>status</c>, <c>list items</c>,
/// <c>list folders</c>, <c>get item</c>). Pur et sans appel processus : les tests
/// unitaires fournissent des sorties fictives. Toute sortie illisible lève
/// <see cref="BitwardenVaultException"/> (ParseError) — jamais de crash silencieux.
/// </summary>
public static class BitwardenOutputParser
{
    /// <summary>
    /// Traduit <c>bw status</c> (« unlocked » / « locked » / « unauthenticated »)
    /// en <see cref="BitwardenVaultState"/>.
    /// </summary>
    public static BitwardenVaultState ParseStatus(string json) => ParseStatusDetails(json).State;

    /// <summary>
    /// Traduit <c>bw status</c> en état détaillé : état du coffre, serveur configuré
    /// (chaîne vide = Bitwarden cloud par défaut), compte connecté et dernière
    /// synchronisation. Les champs absents deviennent des chaînes vides.
    /// </summary>
    public static BitwardenStatusInfo ParseStatusDetails(string json)
    {
        JObject root = ParseObject(json);
        string? status = (string?)root["status"];
        BitwardenVaultState state = status switch
        {
            "unlocked" => BitwardenVaultState.Unlocked,
            "locked" => BitwardenVaultState.Locked,
            "unauthenticated" => BitwardenVaultState.NotLoggedIn,
            _ => throw ParseError($"Statut bw inattendu : « {status ?? "(absent)"} ».")
        };

        return new BitwardenStatusInfo(
            state,
            (string?)root["serverUrl"] ?? string.Empty,
            (string?)root["userEmail"] ?? string.Empty,
            (string?)root["userId"] ?? string.Empty,
            (string?)root["lastSync"] ?? string.Empty);
    }

    /// <summary>
    /// Traduit <c>bw list folders</c> en table id → nom de dossier (pour libeller
    /// l'aperçu des items).
    /// </summary>
    public static IReadOnlyDictionary<string, string> ParseFolders(string json)
    {
        JArray array = ParseArray(json);
        Dictionary<string, string> folders = new(StringComparer.Ordinal);
        foreach (JToken token in array)
        {
            string id = (string?)token["id"] ?? string.Empty;
            string name = (string?)token["name"] ?? string.Empty;
            if (id.Length > 0) folders[id] = name;
        }
        return folders;
    }

    /// <summary>
    /// Traduit <c>bw list items</c> en aperçus sans secret. Seuls les items de
    /// connexion (objet <c>login</c> présent) sont conservés — cartes, notes et
    /// identités n'ont pas d'identifiant à remplir.
    /// </summary>
    /// <param name="json">Sortie de <c>bw list items</c>.</param>
    /// <param name="folderNames">Table id → nom (de <see cref="ParseFolders"/>), facultative.</param>
    public static IReadOnlyList<BitwardenListItem> ParseItems(
        string json,
        IReadOnlyDictionary<string, string>? folderNames = null)
    {
        JArray array = ParseArray(json);
        List<BitwardenListItem> items = [];
        foreach (JToken token in array)
        {
            JToken? login = token["login"];
            if (login is not JObject) continue;   // pas un item de connexion

            string folderId = (string?)token["folderId"] ?? string.Empty;
            string folder = folderNames != null && folderNames.TryGetValue(folderId, out string? name)
                ? name
                : string.Empty;

            items.Add(new BitwardenListItem(
                Id: (string?)token["id"] ?? string.Empty,
                Name: (string?)token["name"] ?? string.Empty,
                Username: (string?)login["username"] ?? string.Empty,
                Uri: FirstUri(login),
                Folder: folder));
        }
        return items;
    }

    /// <summary>
    /// Traduit <c>bw get item</c> en détail complet : identifiant, mot de passe,
    /// domaine (champ personnalisé « domain »), URI et TOTP éventuel.
    /// </summary>
    public static BitwardenItemDetail ParseItem(string json)
    {
        JObject root = ParseObject(json);
        JToken? login = root["login"] is JObject loginObject ? loginObject : null;
        if (login == null)
            throw ParseError("L'item bw ne contient pas d'objet « login » (item de connexion attendu).");

        return new BitwardenItemDetail(
            Id: (string?)root["id"] ?? string.Empty,
            Name: (string?)root["name"] ?? string.Empty,
            Username: (string?)login["username"] ?? string.Empty,
            Password: (string?)login["password"] ?? string.Empty,
            Domain: FindDomainField(root),
            Uri: FirstUri(login),
            Totp: (string?)login["totp"] ?? string.Empty);
    }

    /// <summary>
    /// Domaine d'authentification : champ personnalisé nommé « domain »
    /// (insensible à la casse) de l'item — jamais deviné depuis l'URI.
    /// </summary>
    private static string FindDomainField(JObject item)
    {
        if (item["fields"] is not JArray fields) return string.Empty;
        foreach (JToken field in fields)
        {
            string name = (string?)field["name"] ?? string.Empty;
            if (string.Equals(name, "domain", StringComparison.OrdinalIgnoreCase))
                return (string?)field["value"] ?? string.Empty;
        }
        return string.Empty;
    }

    /// <summary>Première URI déclarée par l'item de connexion, sinon chaîne vide.</summary>
    private static string FirstUri(JToken login)
    {
        if (login["uris"] is not JArray uris || uris.Count == 0) return string.Empty;
        return (string?)uris[0]["uri"] ?? string.Empty;
    }

    private static JObject ParseObject(string json)
    {
        try
        {
            return JToken.Parse(json ?? string.Empty) as JObject
                ?? throw ParseError("Objet JSON attendu dans la sortie bw.");
        }
        catch (JsonException ex)
        {
            throw ParseError("Sortie bw illisible (JSON invalide).", ex);
        }
    }

    private static JArray ParseArray(string json)
    {
        try
        {
            return JToken.Parse(json ?? string.Empty) as JArray
                ?? throw ParseError("Tableau JSON attendu dans la sortie bw.");
        }
        catch (JsonException ex)
        {
            throw ParseError("Sortie bw illisible (JSON invalide).", ex);
        }
    }

    private static BitwardenVaultException ParseError(string message, Exception? inner = null) =>
        new(message, BitwardenErrorReason.ParseError, inner);
}
