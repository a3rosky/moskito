using System.Text.RegularExpressions;

namespace Moskito.Services.Bitwarden;

/// <summary>
/// Logique pure des références <c>bw:&lt;id-ou-nom&gt;</c> portées par l'attribut
/// <c>MoskitoCredential</c> d'une connexion. Aucun appel processus ni réseau :
/// tout est testable unitairement.
/// </summary>
public static partial class BitwardenReference
{
    /// <summary>Préfixe d'une référence d'item du coffre Bitwarden/Vaultwarden.</summary>
    public const string Prefix = "bw:";

    /// <summary>Vrai si <paramref name="value"/> est une référence <c>bw:</c>.</summary>
    public static bool IsReference(string? value) =>
        value != null && value.TrimStart().StartsWith(Prefix, StringComparison.OrdinalIgnoreCase);

    /// <summary>Construit la référence à stocker dans <c>MoskitoCredential</c>.</summary>
    public static string Format(string idOrName) => Prefix + (idOrName ?? string.Empty).Trim();

    /// <summary>
    /// Extrait la cible (id ou nom d'item) d'une référence <c>bw:&lt;cible&gt;</c>.
    /// Faux si ce n'est pas une référence ou si la cible est vide.
    /// </summary>
    public static bool TryParse(string? value, out string target)
    {
        target = string.Empty;
        if (string.IsNullOrWhiteSpace(value)) return false;

        string trimmed = value.Trim();
        if (!trimmed.StartsWith(Prefix, StringComparison.OrdinalIgnoreCase)) return false;

        target = trimmed[Prefix.Length..].Trim();
        return target.Length > 0;
    }

    /// <summary>
    /// Vrai si la cible ressemble à un identifiant d'item (GUID, avec ou sans
    /// tirets) et non à un nom recherché.
    /// </summary>
    public static bool LooksLikeItemId(string target)
    {
        if (string.IsNullOrWhiteSpace(target)) return false;
        return Guid.TryParse(target, out _) || HexIdRegex().IsMatch(target);
    }

    /// <summary>
    /// Choisit l'item à résoudre parmi les candidats d'une recherche par nom :
    /// correspondance exacte sur le nom (insensible à la casse), sinon résultat
    /// unique. Lève <see cref="BitwardenVaultException"/> si aucun candidat
    /// (ItemNotFound) ou si le choix est ambigu (AmbiguousItem).
    /// </summary>
    public static BitwardenListItem SelectByName(IReadOnlyList<BitwardenListItem> candidates, string name)
    {
        ArgumentNullException.ThrowIfNull(candidates);
        if (string.IsNullOrWhiteSpace(name))
            throw new BitwardenVaultException(
                "Référence d'identifiant vide — attendu « bw:<id-ou-nom> ».",
                BitwardenErrorReason.ItemNotFound);

        List<BitwardenListItem> exact = candidates
            .Where(item => string.Equals(item.Name, name.Trim(), StringComparison.OrdinalIgnoreCase))
            .ToList();

        return exact.Count switch
        {
            1 => exact[0],
            > 1 => throw new BitwardenVaultException(
                $"Plusieurs items du coffre portent le nom « {name.Trim()} » — utilisez leur identifiant (bw:<id>).",
                BitwardenErrorReason.AmbiguousItem),
            0 when candidates.Count == 1 => candidates[0],
            0 when candidates.Count == 0 => throw new BitwardenVaultException(
                $"Aucun item du coffre ne correspond à « {name.Trim()} ».",
                BitwardenErrorReason.ItemNotFound),
            _ => throw new BitwardenVaultException(
                $"La recherche « {name.Trim()} » renvoie {candidates.Count} items — précisez le nom exact ou utilisez « bw:<id> ».",
                BitwardenErrorReason.AmbiguousItem)
        };
    }

    /// <summary>GUID sans tirets (32 hexadécimaux), accepté par la CLI bw.</summary>
    [GeneratedRegex("^[0-9a-fA-F]{32}$")]
    private static partial Regex HexIdRegex();
}
