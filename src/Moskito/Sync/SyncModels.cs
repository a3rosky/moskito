namespace Moskito.Sync;

/// <summary>
/// Mode de synchronisation choisi dans les options. Modifiable à tout moment
/// sans perte de données : l'état local reste la référence et chaque transport
/// conserve sa propre mémoire de versions (voir <see cref="SyncStateStore"/>).
/// </summary>
public enum SyncMode
{
    /// <summary>Synchronisation désactivée.</summary>
    Off,

    /// <summary>Serveur Moskito (REST) — src/Moskito.SyncServer, Docker ou binaire.</summary>
    Server,

    /// <summary>
    /// Dossier partagé (Google Drive, Nextcloud, Syncthing, SMB…) : mêmes blobs
    /// chiffrés déposés comme fichiers, la réplication passe par le client de
    /// fichiers du système — aucun serveur à installer.
    /// </summary>
    Folder
}

/// <summary>État de la synchronisation, publié par le moteur (événements C#).</summary>
public enum SyncStatus
{
    /// <summary>À jour, ou inactif (message explicite).</summary>
    Idle,

    /// <summary>Passage de synchronisation en cours.</summary>
    Syncing,

    /// <summary>Serveur injoignable — file d'attente locale, retry avec backoff.</summary>
    Offline,

    /// <summary>Conflit détecté : copie locale conservée en *.conflict-&lt;date&gt;.</summary>
    Conflict,

    /// <summary>Erreur (secret incorrect, fichier illisible…).</summary>
    Error
}

/// <summary>
/// Instantané d'état de la synchronisation : statut, dernière synchro réussie,
/// message lisible et fichiers de conflit récents (jamais de données perdues).
/// </summary>
public sealed record SyncStateInfo(SyncStatus Status, DateTime? LastSyncUtc, string Message, IReadOnlyList<string> Conflicts)
{
    public static readonly SyncStateInfo Initial = new(SyncStatus.Idle, null, "Synchronisation inactive.", []);
}

/// <summary>Fichier suivi par la synchro : nom du blob distant et chemin local.</summary>
public sealed record SyncBlobSpec(string Name, string FilePath);

/// <summary>
/// Métadonnées d'un blob distant (version monotone, date de mise à jour).
/// <see cref="ContentHash"/> (empreinte SHA-256 hexadécimale du contenu stocké,
/// quand le transport sait la fournir) permet de détecter une réécriture en
/// place du distant — typiquement deux machines écrasées par un client de
/// fichiers sans coordination des versions.
/// </summary>
public sealed record RemoteBlobInfo(string Name, long Version, DateTime UpdatedUtc, string? ContentHash = null);

/// <summary>Contenu d'un blob distant (chiffré) et ses métadonnées.</summary>
public sealed record RemoteBlobContent(RemoteBlobInfo Info, byte[] Content);

/// <summary>
/// Conflit d'écriture côté serveur (If-Match obsolète) : le blob distant a été
/// modifié depuis notre dernière synchro. Porte la version courante pour réconcilier.
/// </summary>
public sealed class SyncConflictException(string message, long currentVersion) : Exception(message)
{
    public long CurrentVersion { get; } = currentVersion;
}

/// <summary>Argument d'événement : un fichier distant vient d'être appliqué localement.</summary>
public sealed class SyncFileAppliedEventArgs(string name, string filePath) : EventArgs
{
    public string Name { get; } = name;
    public string FilePath { get; } = filePath;
}

/// <summary>
/// Transport de synchro — la « source de vérité » du moteur : list/read/write
/// des blobs opaques + versions monotones, avec écriture conditionnelle.
/// Deux implémentations : le serveur Moskito en HTTP
/// (<see cref="SyncHttpClient"/>) et un simple dossier partagé
/// (<see cref="FolderSyncTransport"/>). Le merge (LWW sans perte) vit dans le
/// moteur : il est identique quel que soit le transport.
/// Abstraction testable : les tests du moteur utilisent un transport en mémoire.
/// </summary>
public interface ISyncTransport
{
    /// <summary>
    /// Clé d'état du transport : chaque transport conserve sa propre mémoire de
    /// versions dans `sync-state.json`, ce qui rend le changement de mode sans
    /// perte (premier cycle = poussée complète, retour = reprise exacte).
    /// </summary>
    string StateKey => "default";
    /// <summary>Versions distantes de tous les blobs (métadonnées seules).</summary>
    Task<IReadOnlyDictionary<string, RemoteBlobInfo>> ListAsync(CancellationToken ct = default);

    /// <summary>Contenu distant d'un blob (chiffré), ou null s'il n'existe pas.</summary>
    Task<RemoteBlobContent?> GetAsync(string name, CancellationToken ct = default);

    /// <summary>
    /// Écrit un blob avec contrôle If-Match : `ifMatch = 0` crée, `ifMatch > 0`
    /// exige cette version. Lève <see cref="SyncConflictException"/> si la condition
    /// n'est pas remplie. Renvoie la nouvelle version.
    /// </summary>
    Task<RemoteBlobInfo> PutAsync(string name, byte[] content, long ifMatch, CancellationToken ct = default);
}
