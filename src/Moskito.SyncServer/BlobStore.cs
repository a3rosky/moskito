using System.Text.Json;
using System.Text.RegularExpressions;

namespace Moskito.SyncServer;

/// <summary>Métadonnées d'un blob : nom, version monotone, date de mise à jour (UTC).</summary>
public sealed record BlobInfo(string Name, long Version, DateTime UpdatedUtc);

/// <summary>Contenu d'un blob et ses métadonnées.</summary>
public sealed record BlobContent(BlobInfo Info, byte[] Content);

/// <summary>
/// Résultat d'une écriture conditionnelle : soit succès (nouvelle version),
/// soit conflit avec la version courante (If-Match obsolète).
/// </summary>
public sealed record PutResult(bool Success, BlobInfo? Current)
{
    public static PutResult Ok(BlobInfo info) => new(true, info);
    public static PutResult Conflict(BlobInfo? current) => new(false, current);
}

/// <summary>
/// Stockage par blobs nommés avec numéro de version monotone. Un blob = un
/// fichier JSON (version, date, contenu en base64) écrit atomiquement
/// (écriture temporaire puis renommage) : jamais de version en demi-teinte.
/// Les écritures sont serialisées par un verrou interne (instance unique).
/// </summary>
public sealed class BlobStore
{
    /// <summary>Noms acceptés : minuscules, chiffres, point, tiret, underscore (64 max) — pas de traversée de chemin.</summary>
    private static readonly Regex NamePattern = new("^[a-z0-9][a-z0-9._-]{0,63}$", RegexOptions.Compiled);

    private readonly string _blobsDirectory;
    private readonly object _lock = new();

    /// <summary>Enveloppe de stockage d'un blob (un seul fichier atomique).</summary>
    private sealed class Envelope
    {
        public long Version { get; set; }
        public DateTime UpdatedUtc { get; set; }
        public string Content { get; set; } = string.Empty;
    }

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase
    };

    public BlobStore(string dataDirectory)
    {
        _blobsDirectory = Path.Combine(dataDirectory, "blobs");
        Directory.CreateDirectory(_blobsDirectory);
    }

    public static bool IsValidName(string name) => NamePattern.IsMatch(name);

    /// <summary>Liste les métadonnées de tous les blobs (sans le contenu).</summary>
    public IReadOnlyList<BlobInfo> List()
    {
        List<BlobInfo> result = [];
        foreach (string path in Directory.EnumerateFiles(_blobsDirectory, "*.blob"))
        {
            Envelope? envelope = ReadEnvelope(Path.GetFileNameWithoutExtension(path));
            if (envelope != null)
                result.Add(new BlobInfo(Path.GetFileNameWithoutExtension(path), envelope.Version, envelope.UpdatedUtc));
        }

        return result.OrderBy(b => b.Name, StringComparer.Ordinal).ToList();
    }

    /// <summary>Version courante d'un blob, ou null s'il n'existe pas.</summary>
    public BlobInfo? Info(string name)
    {
        if (!IsValidName(name)) return null;
        Envelope? envelope = ReadEnvelope(name);
        return envelope == null ? null : new BlobInfo(name, envelope.Version, envelope.UpdatedUtc);
    }

    /// <summary>Contenu complet d'un blob, ou null s'il n'existe pas.</summary>
    public BlobContent? Read(string name)
    {
        if (!IsValidName(name)) return null;
        Envelope? envelope = ReadEnvelope(name);
        if (envelope == null) return null;
        return new BlobContent(
            new BlobInfo(name, envelope.Version, envelope.UpdatedUtc),
            Convert.FromBase64String(envelope.Content));
    }

    /// <summary>
    /// Écrit un blob avec contrôle de version (If-Match) :
    /// `expectedVersion == null` → écriture inconditionnelle ;
    /// `expectedVersion == 0` → création uniquement (échec si le blob existe) ;
    /// `expectedVersion > 0` → écriture seulement si la version courante correspond.
    /// Renvoie `Conflict` avec la version courante en cas de condition non remplie.
    /// </summary>
    public PutResult Put(string name, byte[] content, long? expectedVersion)
    {
        if (!IsValidName(name)) throw new ArgumentException("Nom de blob invalide.", nameof(name));

        lock (_lock)
        {
            Envelope? current = ReadEnvelope(name);

            if (expectedVersion is long expected)
            {
                long currentVersion = current?.Version ?? 0;
                if (expected == 0 && current != null)
                    return PutResult.Conflict(Info(name));
                if (expected != 0 && currentVersion != expected)
                    return PutResult.Conflict(Info(name));
            }

            Envelope envelope = new()
            {
                Version = (current?.Version ?? 0) + 1,
                UpdatedUtc = DateTime.UtcNow,
                Content = Convert.ToBase64String(content)
            };
            WriteAtomic(PathFor(name), JsonSerializer.Serialize(envelope, JsonOptions));
            return PutResult.Ok(new BlobInfo(name, envelope.Version, envelope.UpdatedUtc));
        }
    }

    // ----- Stockage atomique -----

    private string PathFor(string name) => Path.Combine(_blobsDirectory, name + ".blob");

    private Envelope? ReadEnvelope(string name)
    {
        try
        {
            string path = PathFor(name);
            if (!File.Exists(path)) return null;
            return JsonSerializer.Deserialize<Envelope>(File.ReadAllText(path), JsonOptions);
        }
        catch
        {
            // Fichier illisible (écriture concurrente externe, corruption) : traité comme absent.
            return null;
        }
    }

    private static void WriteAtomic(string path, string json)
    {
        string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        File.WriteAllText(temp, json);
        File.Move(temp, path, overwrite: true);
    }
}
