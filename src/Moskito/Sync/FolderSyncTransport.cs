using System.Text.Json;
using System.Text.RegularExpressions;

namespace Moskito.Sync;

/// <summary>
/// Transport « dossier partagé » : les blobs chiffrés (enveloppe « MKSV1 »
/// produit par <see cref="SyncCrypto"/>) sont déposés comme de simples fichiers
/// dans un dossier local — Google Drive, Nextcloud, Syncthing, SMB… Aucun
/// serveur à installer : la réplication est assurée par le client de fichiers
/// du système. Le contenu reste opaque (chiffré côté client) même si le dossier
/// est public.
///
/// Même protocole que le serveur Moskito : un fichier par blob (enveloppe JSON
/// portant la version monotone, la date et le contenu en base64), écriture
/// conditionnelle de type If-Match, écriture atomique (temporaire puis
/// renommage — jamais de version en demi-teinte).
///
/// Règles de robustesse :
/// - **lecture tolérante** : un fichier en cours d'écriture (client de fichiers
///   au milieu d'un téléchargement) ou illisible est ignoré et repris au
///   passage suivant — comme un blob absent ;
/// - **écriture vérifiée** : après l'écriture, le fichier est relu ; si un autre
///   écrivain a pris la place entre-temps, un
///   <see cref="SyncConflictException"/> est signalé — jamais d'écrasement
///   silencieux ;
/// - les fichiers temporaires de synchronisation (*.tmp) et les fichiers
///   parasites (.DS_Store, desktop.ini…) sont ignorés.
/// </summary>
public sealed class FolderSyncTransport : ISyncTransport
{
    /// <summary>Noms acceptés : minuscules, chiffres, point, tiret, underscore (64 max.) — pas de traversée de chemin.</summary>
    private static readonly Regex NamePattern = new("^[a-z0-9][a-z0-9._-]{0,63}$", RegexOptions.Compiled);

    private const string BlobExtension = ".blob";

    private readonly string _folder;
    private readonly object _lock = new();

    /// <summary>Enveloppe de stockage d'un blob (identique au serveur Moskito).</summary>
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

    /// <summary>Dossier partagé racine (créé à la première écriture s'il n'existe pas).</summary>
    public FolderSyncTransport(string folder)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(folder);
        _folder = Path.GetFullPath(folder);
    }

    /// <summary>Chemin absolu du dossier partagé.</summary>
    public string Folder => _folder;

    /// <summary>Chaque dossier partagé est un distant différent : sa propre section d'état.</summary>
    public string StateKey => "folder:" + _folder;

    // ----- ISyncTransport -----

    public Task<IReadOnlyDictionary<string, RemoteBlobInfo>> ListAsync(CancellationToken ct = default)
    {
        lock (_lock)
        {
            Dictionary<string, RemoteBlobInfo> result = new(StringComparer.Ordinal);
            foreach (string path in EnumerateBlobFiles())
            {
                ct.ThrowIfCancellationRequested();
                string name = Path.GetFileName(path);
                name = name[..^BlobExtension.Length];
                Envelope? envelope = ReadEnvelope(path);
                byte[]? content = Decode(envelope);
                if (envelope == null || content == null) continue; // écriture en cours : repris au tour suivant
                result[name] = ToInfo(name, envelope, content);
            }

            return Task.FromResult((IReadOnlyDictionary<string, RemoteBlobInfo>)result);
        }
    }

    public Task<RemoteBlobContent?> GetAsync(string name, CancellationToken ct = default)
    {
        if (!IsValidName(name)) return Task.FromResult<RemoteBlobContent?>(null);
        lock (_lock)
        {
            Envelope? envelope = ReadEnvelope(PathFor(name));
            byte[]? content = Decode(envelope);
            if (envelope == null || content == null) return Task.FromResult<RemoteBlobContent?>(null);
            return Task.FromResult<RemoteBlobContent?>(new RemoteBlobContent(ToInfo(name, envelope, content), content));
        }
    }

    public Task<RemoteBlobInfo> PutAsync(string name, byte[] content, long ifMatch, CancellationToken ct = default)
    {
        if (!IsValidName(name)) throw new ArgumentException("Nom de blob invalide.", nameof(name));
        ArgumentNullException.ThrowIfNull(content);

        lock (_lock)
        {
            Envelope? current = ReadEnvelope(PathFor(name));
            long currentVersion = current?.Version ?? 0;

            // Contrôle If-Match identique au serveur : 0 = création uniquement,
            // > 0 = cette version exacte.
            if (ifMatch == 0 && current != null)
                throw new SyncConflictException($"Le blob distant « {name} » existe déjà.", currentVersion);
            if (ifMatch != 0 && currentVersion != ifMatch)
                throw new SyncConflictException($"Version distante « {name} » obsolète (courante : {currentVersion}).", currentVersion);

            Envelope envelope = new()
            {
                Version = currentVersion + 1,
                UpdatedUtc = DateTime.UtcNow,
                Content = Convert.ToBase64String(content)
            };
            WriteAtomic(PathFor(name), JsonSerializer.Serialize(envelope, JsonOptions));

            // Vérification : si un autre écrivain (autre machine, client de
            // fichiers) a pris la place entre-temps, on signale un conflit —
            // jamais d'écrasement silencieux.
            Envelope? readback = ReadEnvelope(PathFor(name));
            byte[]? readbackContent = Decode(readback);
            if (readback == null || readbackContent == null ||
                readback.Version != envelope.Version || !readbackContent.AsSpan().SequenceEqual(content))
            {
                long version = readback?.Version ?? 0;
                throw new SyncConflictException($"Écriture concurrente sur le blob distant « {name} » (courante : {version}).", version);
            }

            return Task.FromResult(ToInfo(name, envelope, content));
        }
    }

    // ----- Fichiers du dossier partagé -----

    private string PathFor(string name) => Path.Combine(_folder, name + BlobExtension);

    /// <summary>
    /// Fichiers de blobs du dossier : extension exacte « .blob » et nom valide.
    /// Les temporaires (*.tmp) et fichiers parasites du client de fichiers sont
    /// ignorés.
    /// </summary>
    private IEnumerable<string> EnumerateBlobFiles()
    {
        string[] entries;
        try
        {
            entries = Directory.Exists(_folder) ? Directory.GetFiles(_folder) : [];
        }
        catch (IOException)
        {
            // Dossier injoignable (réseau, verrou) : repris au passage suivant.
            return [];
        }

        return entries.Where(path =>
            string.Equals(Path.GetExtension(path), BlobExtension, StringComparison.OrdinalIgnoreCase) &&
            IsValidName(Path.GetFileName(path)[..^BlobExtension.Length]));
    }

    private static bool IsValidName(string name) => NamePattern.IsMatch(name);

    /// <summary>Lecture tolérante : fichier en cours d'écriture ou illisible = absent.</summary>
    private static Envelope? ReadEnvelope(string path)
    {
        try
        {
            if (!File.Exists(path)) return null;
            return JsonSerializer.Deserialize<Envelope>(File.ReadAllText(path), JsonOptions);
        }
        catch
        {
            // Écriture concurrente externe, corruption, fichier partiellement
            // téléchargé : traité comme absent (repris au passage suivant).
            return null;
        }
    }

    /// <summary>Décode le contenu base64 ; null si illisible (fichier partiel).</summary>
    private static byte[]? Decode(Envelope? envelope)
    {
        if (envelope == null) return null;
        try
        {
            return Convert.FromBase64String(envelope.Content);
        }
        catch (FormatException)
        {
            return null;
        }
    }

    private static RemoteBlobInfo ToInfo(string name, Envelope envelope, byte[] content) =>
        new(name, envelope.Version, envelope.UpdatedUtc, SyncStateStore.Hash(content));

    /// <summary>Écriture atomique : temporaire dans le dossier puis renommage.</summary>
    private void WriteAtomic(string path, string json)
    {
        Directory.CreateDirectory(_folder);
        string temp = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        File.WriteAllText(temp, json);
        File.Move(temp, path, overwrite: true);
    }
}
