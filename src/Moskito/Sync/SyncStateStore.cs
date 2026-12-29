using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Moskito.Sync;

/// <summary>
/// État local persistant de la synchro (sync-state.json) : par blob, l'empreinte
/// du contenu local et la version distante lors de la dernière synchro réussie.
/// C'est la « file d'attente » offline-first : un contenu local dont l'empreinte
/// diffère de l'état sera poussé dès que le réseau revient — même après redémarrage.
/// Écriture atomique (temporaire puis renommage).
///
/// L'état est découpé **par transport** (clé d'état du <see cref="ISyncTransport"/> :
/// serveur, dossier partagé…) : les numéros de version n'ont de sens que pour un
/// transport donné. Changer de mode ne touche donc jamais à l'état des autres
/// modes — l'état local reste la référence, le premier cycle sur un nouveau
/// transport pousse l'intégralité du local, et revenir à un ancien transport
/// reprend exactement où la synchro s'était arrêtée (sans perte de données).
/// Ancien format (avant les modes multiples) : section héritée « server ».
/// </summary>
public sealed class SyncStateStore
{
    private sealed class BlobState
    {
        public string? LocalHash { get; set; }
        public long RemoteVersion { get; set; }

        /// <summary>Empreinte du contenu distant lors de la dernière synchro (détection de réécriture en place).</summary>
        public string? RemoteHash { get; set; }
    }

    private sealed class TransportState
    {
        public DateTime? LastSyncUtc { get; set; }
        public Dictionary<string, BlobState> Blobs { get; set; } = [];
    }

    private sealed class StateDoc
    {
        // ----- Format hérité (avant les modes multiples) : migré vers la section courante -----

        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public DateTime? LastSyncUtc { get; set; }

        [JsonIgnore(Condition = JsonIgnoreCondition.WhenWritingNull)]
        public Dictionary<string, BlobState>? Blobs { get; set; }

        // ----- Format courant : une section par transport -----
        public Dictionary<string, TransportState> Transports { get; set; } = [];
    }

    private readonly StateDoc _doc;
    private readonly TransportState _section;

    public string Path { get; }

    /// <summary>Clé d'état du transport (voir <see cref="ISyncTransport.StateKey"/>).</summary>
    public string TransportKey { get; }

    /// <summary>Dernière synchro réussie (UTC) pour ce transport, persistée entre les sessions.</summary>
    public DateTime? LastSyncUtc
    {
        get => _section.LastSyncUtc;
        set => _section.LastSyncUtc = value;
    }

    public SyncStateStore(string path, string transportKey = "default")
    {
        Path = path;
        TransportKey = transportKey;

        StateDoc doc = new();
        try
        {
            if (File.Exists(path))
            {
                StateDoc? loaded = JsonSerializer.Deserialize<StateDoc>(File.ReadAllText(path));
                if (loaded != null) doc = loaded;
            }
        }
        catch
        {
            // État illisible : on repart d'un état vide (la resynchro est sans perte).
        }

        doc.Transports ??= [];
        if (!doc.Transports.TryGetValue(transportKey, out TransportState? section) || section == null)
        {
            // Section absente — migration du format hérité : les anciennes
            // versions ne connaissaient que le serveur, la section courante
            // l'adopte ; les sections des autres transports sont préservées.
            section = new TransportState { LastSyncUtc = doc.LastSyncUtc, Blobs = doc.Blobs ?? [] };
            doc.Transports[transportKey] = section;
        }

        section.Blobs ??= [];
        _doc = doc;
        _section = section;
    }

    /// <summary>Empreinte locale, version distante et empreinte distante connues pour un blob.</summary>
    public (string? LocalHash, long RemoteVersion, string? RemoteHash) Get(string name) =>
        _section.Blobs.TryGetValue(name, out BlobState? state)
            ? (state.LocalHash, state.RemoteVersion, state.RemoteHash)
            : (null, 0, null);

    public void Set(string name, string? localHash, long remoteVersion, string? remoteHash = null) =>
        _section.Blobs[name] = new BlobState { LocalHash = localHash, RemoteVersion = remoteVersion, RemoteHash = remoteHash };

    /// <summary>Persiste l'état (écriture atomique).</summary>
    public void Save()
    {
        try
        {
            string? directory = System.IO.Path.GetDirectoryName(Path);
            if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
            string temp = Path + "." + Guid.NewGuid().ToString("N") + ".tmp";
            File.WriteAllText(temp, JsonSerializer.Serialize(_doc));
            File.Move(temp, Path, overwrite: true);
        }
        catch
        {
            // Non fatal : l'état sera recalculé au prochain passage.
        }
    }

    /// <summary>Empreinte SHA-256 hexadécimale d'un contenu (plaintext local ou blob stocké).</summary>
    public static string Hash(byte[] content) => Convert.ToHexString(SHA256.HashData(content)).ToLowerInvariant();
}
