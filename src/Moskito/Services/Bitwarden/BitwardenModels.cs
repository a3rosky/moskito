namespace Moskito.Services.Bitwarden;

/// <summary>
/// État du coffre Bitwarden/Vaultwarden tel que rapporté par la CLI officielle
/// <c>bw</c> (commande <c>status</c>), enrichi de l'état de détection de la CLI.
/// </summary>
public enum BitwardenVaultState
{
    /// <summary>CLI <c>bw</c> introuvable sur la machine.</summary>
    NotInstalled,

    /// <summary><c>bw status</c> → « unauthenticated » : aucune session ouverte.</summary>
    NotLoggedIn,

    /// <summary><c>bw status</c> → « locked » : session ouverte mais coffre verrouillé.</summary>
    Locked,

    /// <summary>Coffre déverrouillé (clés utilisables).</summary>
    Unlocked
}

/// <summary>Raison machine d'une erreur <see cref="BitwardenVaultException"/>.</summary>
public enum BitwardenErrorReason
{
    /// <summary>CLI <c>bw</c> absente.</summary>
    CliNotFound,

    /// <summary>Aucune session ouverte (« unauthenticated »).</summary>
    NotLoggedIn,

    /// <summary>Coffre verrouillé.</summary>
    Locked,

    /// <summary>Jeton de session expiré ou invalide — re-déverrouillage requis.</summary>
    SessionExpired,

    /// <summary>Mot de passe maître vide ou incorrect.</summary>
    InvalidMasterPassword,

    /// <summary>Plusieurs items correspondent à la référence demandée.</summary>
    AmbiguousItem,

    /// <summary>Aucun item ne correspond à la référence demandée.</summary>
    ItemNotFound,

    /// <summary>Sortie de la CLI illisible (JSON invalide ou champ absent).</summary>
    ParseError,

    /// <summary>URL de serveur invalide (une adresse http(s) est attendue).</summary>
    InvalidServerUrl,

    /// <summary>Échec générique de la commande <c>bw</c>.</summary>
    CommandFailed
}

/// <summary>
/// Erreur de la CLI <c>bw</c> ou du coffre distant (Bitwarden/Vaultwarden) —
/// toujours accompagnée d'un message en français prêt à afficher.
/// </summary>
public sealed class BitwardenVaultException(
    string message,
    BitwardenErrorReason reason,
    Exception? inner = null) : Exception(message, inner)
{
    /// <summary>Raison machine de l'erreur (pour un traitement différencié côté appelant).</summary>
    public BitwardenErrorReason Reason { get; } = reason;
}

/// <summary>
/// Aperçu d'un item de connexion (type « login ») du coffre — sans secret :
/// l'identifiant et l'URI servent à la liste, le nom à la recherche.
/// </summary>
public sealed record BitwardenListItem(
    string Id,
    string Name,
    string Username,
    string Uri,
    string Folder);

/// <summary>
/// Détail complet d'un item de connexion. Le mot de passe et le TOTP ne
/// transitent qu'en mémoire : ils ne sont jamais écrits sur disque.
/// </summary>
public sealed record BitwardenItemDetail(
    string Id,
    string Name,
    string Username,
    string Password,
    string Domain,
    string Uri,
    string Totp);

/// <summary>
/// Identifiant résolu depuis le coffre, prêt à remplir une connexion.
/// <see cref="ItemRef"/> est la référence <c>bw:&lt;id&gt;</c> à stocker dans
/// l'attribut <c>MoskitoCredential</c> de la connexion (jamais le mot de passe).
/// <see cref="Name"/> est le nom de l'item dans le coffre tierce (vide si inconnu) —
/// il sert à nommer l'item lors d'un import vers le coffre intégré.
/// </summary>
public sealed record BitwardenCredential(
    string Username,
    string Password,
    string Domain,
    string ItemRef,
    string Name = "");

/// <summary>
/// État détaillé du coffre tel que rapporté par <c>bw status</c> : état de la
/// session, serveur configuré (chaîne vide = Bitwarden cloud par défaut) et
/// compte éventuellement connecté. Les champs sont toujours non nuls (« » si absents).
/// </summary>
public sealed record BitwardenStatusInfo(
    BitwardenVaultState State,
    string ServerUrl,
    string UserEmail,
    string UserId,
    string LastSync);

/// <summary>
/// Rapport structuré du « test de connexion » du coffre tierce : CLI présente ?
/// version ? serveur atteignable ? session ouverte/verrouillée ? compte connecté ?
/// <see cref="Messages"/> contient des phrases en français prêtes à afficher.
/// <see cref="State"/> vaut null quand l'état n'a pas pu être déterminé.
/// </summary>
public sealed record BitwardenConnectionReport(
    bool CliFound,
    string? CliPath,
    string? CliVersion,
    string ServerUrl,
    bool? ServerReachable,
    BitwardenVaultState? State,
    string? AccountEmail,
    IReadOnlyList<string> Messages)
{
    /// <summary>Vrai si un serveur personnalisé est configuré (sinon : Bitwarden cloud par défaut).</summary>
    public bool ServerConfigured => !string.IsNullOrEmpty(ServerUrl);

    /// <summary>Vrai si un compte est connecté (session ouverte, verrouillée ou non).</summary>
    public bool AccountConnected => State is BitwardenVaultState.Locked or BitwardenVaultState.Unlocked;

    /// <summary>Vrai si la session est ouverte mais le coffre verrouillé.</summary>
    public bool VaultLocked => State == BitwardenVaultState.Locked;

    /// <summary>Vrai si le coffre est prêt à résoudre des identifiants (CLI présente et déverrouillée).</summary>
    public bool IsReady => CliFound && State == BitwardenVaultState.Unlocked;
}

/// <summary>
/// Source d'identifiants du coffre tierce, vue par la synchronisation vers le
/// coffre intégré. <see cref="BitwardenVaultService"/> l'implémente ; les tests
/// fournissent un double trivial.
/// </summary>
public interface IBitwardenVaultSource
{
    /// <summary>Aperçus des items de connexion (recherche facultative).</summary>
    Task<IReadOnlyList<BitwardenListItem>> ListItemsAsync(string? search = null, CancellationToken ct = default);

    /// <summary>Détail complet d'un item (identifiant, mot de passe, domaine…).</summary>
    Task<BitwardenItemDetail> GetItemAsync(string idOrName, CancellationToken ct = default);
}
