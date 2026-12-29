using System.Security;
using mRemoteNG.Security;
using mRemoteNG.Security.SymmetricEncryption;
using Moskito.Services.Bitwarden;
using Newtonsoft.Json;

namespace Moskito.Security;

/// <summary>Identifiant stocké dans le coffre (jamais en clair sur le disque).</summary>
public sealed class VaultItem
{
    public string Name { get; set; } = string.Empty;
    public string Username { get; set; } = string.Empty;
    public string Domain { get; set; } = string.Empty;
    public string Password { get; set; } = string.Empty;
    public string Description { get; set; } = string.Empty;
}

/// <summary>Erreur du coffre (mauvais mot de passe maître, fichier illisible…).</summary>
public sealed class VaultException(string message, Exception? inner = null) : Exception(message, inner);

/// <summary>Issue d'un import d'identifiant tierce vers le coffre intégré.</summary>
public enum VaultImportResult
{
    /// <summary>Nouvel identifiant créé dans le coffre intégré.</summary>
    Imported,

    /// <summary>Identifiant existant remplacé (écrasement demandé).</summary>
    Updated,

    /// <summary>Identifiant déjà présent — ignoré (écrasement désactivé).</summary>
    SkippedExisting
}

/// <summary>
/// Rapport de synchronisation en masse du coffre tierce vers le coffre intégré :
/// compteurs par issue et messages explicites (un par item traité) — chaque
/// import reste visible, jamais de copie silencieuse.
/// </summary>
public sealed record VaultSyncReport(
    int Imported,
    int Updated,
    int Skipped,
    int Failed,
    IReadOnlyList<string> Messages);

/// <summary>
/// Coffre à mots de passe de Moskito : liste d'identifiants réutilisables entre
/// connexions, chiffrée au repos (AES-GCM, clé dérivée PBKDF2 du mot de passe
/// maître — même provider que le fichier de connexions de mRemoteNG).
/// Le coffre est verrouillé par défaut : rien n'est lisible sans le mdp maître.
/// </summary>
public sealed class VaultService
{
    /// <summary>Modifiable pour les tests ; chemin par défaut : ~/.config/Moskito/vault.enc</summary>
    public static string VaultPath { get; set; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "Moskito", "vault.enc");

    private List<VaultItem>? _items;          // null = verrouillé
    private SecureString? _masterPassword;    // requis pour ré-écrire après modification

    public bool IsUnlocked => _items != null;

    public bool Exists => File.Exists(VaultPath);

    public IReadOnlyList<VaultItem> Items => _items ?? [];

    /// <summary>Crée un coffre vide protégé par un nouveau mot de passe maître.</summary>
    public void Create(string masterPassword)
    {
        if (string.IsNullOrEmpty(masterPassword))
            throw new VaultException("Le mot de passe maître ne peut pas être vide.");
        if (Exists)
            throw new VaultException("Un coffre existe déjà.");

        _items = [];
        _masterPassword = masterPassword.ConvertToSecureString();
        Persist();

        // Synchronisation multi-machines : la clé de chiffrement des blobs dérive
        // du mot de passe maître — le serveur ne voit que du chiffré.
        Sync.SyncService.Instance.SetMasterPassword(masterPassword);
    }

    /// <summary>Déverrouille le coffre ; lève VaultException si le mdp maître est faux.</summary>
    public void Unlock(string masterPassword)
    {
        if (!Exists) throw new VaultException("Aucun coffre n'existe.");
        if (string.IsNullOrEmpty(masterPassword))
            throw new VaultException("Le mot de passe maître ne peut pas être vide.");

        try
        {
            string cipherText = File.ReadAllText(VaultPath);
            AeadCryptographyProvider provider = new();
            string json = provider.Decrypt(cipherText, masterPassword.ConvertToSecureString());
            List<VaultItem>? items = JsonConvert.DeserializeObject<List<VaultItem>>(json);
            if (items == null) throw new VaultException("Contenu du coffre illisible.");

            _items = items;
            _masterPassword = masterPassword.ConvertToSecureString();

            // Synchro : même secret que le coffre (transparent pour l'utilisateur).
            Sync.SyncService.Instance.SetMasterPassword(masterPassword);
        }
        catch (VaultException)
        {
            throw;
        }
        catch (Exception ex)
        {
            _items = null;
            _masterPassword = null;
            throw new VaultException("Mot de passe maître incorrect ou coffre illisible.", ex);
        }
    }

    public void Lock()
    {
        _items = null;
        _masterPassword = null;

        // Synchro : on oublie le secret (les blobs restent chiffrés au repos).
        Sync.SyncService.Instance.ClearSecret();
    }

    // ----- CRUD (nécessite un coffre déverrouillé) -----

    public IEnumerable<string> Names()
    {
        EnsureUnlocked();
        return _items!.Select(i => i.Name).OrderBy(n => n, StringComparer.CurrentCulture);
    }

    public VaultItem? Get(string name)
    {
        EnsureUnlocked();
        return _items!.FirstOrDefault(i => string.Equals(i.Name, name, StringComparison.CurrentCultureIgnoreCase));
    }

    /// <summary>Ajoute ou remplace un identifiant (par nom) et persiste le coffre.</summary>
    public void Put(VaultItem item)
    {
        EnsureUnlocked();
        if (string.IsNullOrWhiteSpace(item.Name))
            throw new VaultException("L'identifiant doit avoir un nom.");

        VaultItem? existing = Get(item.Name);
        if (existing != null) _items!.Remove(existing);
        _items!.Add(item);
        Persist();
    }

    public void Remove(string name)
    {
        EnsureUnlocked();
        VaultItem? existing = Get(name);
        if (existing == null) return;
        _items!.Remove(existing);
        Persist();
    }

    // ----- Import depuis un coffre tierce (Bitwarden/Vaultwarden) -----

    /// <summary>
    /// Copie un identifiant du coffre tierce vers le coffre intégré, sous le nom
    /// <c>bw:&lt;nom&gt;</c> (le préfixe marque la provenance tierce). Un doublon
    /// est géré explicitement : sans <paramref name="overwrite"/> il est ignoré
    /// (<see cref="VaultImportResult.SkippedExisting"/>), sinon il est remplacé
    /// (<see cref="VaultImportResult.Updated"/>). N'est <b>jamais</b> appelé
    /// automatiquement : chaque import est une action explicite de l'utilisateur.
    /// </summary>
    public VaultImportResult ImportFrom(BitwardenCredential credential, bool overwrite)
    {
        ArgumentNullException.ThrowIfNull(credential);
        EnsureUnlocked();

        string name = BuildImportedName(credential);
        VaultItem imported = new()
        {
            Name = name,
            Username = credential.Username,
            Domain = credential.Domain,
            Password = credential.Password,
            Description = $"Importé du coffre Bitwarden/Vaultwarden (référence {credential.ItemRef})."
        };

        if (Get(name) != null)
        {
            if (!overwrite) return VaultImportResult.SkippedExisting;
            Put(imported);
            return VaultImportResult.Updated;
        }

        Put(imported);
        return VaultImportResult.Imported;
    }

    /// <summary>
    /// Synchronisation en masse des identifiants du coffre tierce vers le coffre
    /// intégré (utile au premier paramétrage) : chaque item est importé
    /// explicitement et compté, les échecs isolés n'interrompent pas la passe.
    /// Optionnel et <b>jamais automatique</b> — à déclencher depuis les
    /// paramètres uniquement.
    /// </summary>
    /// <param name="source">Coffre tierce (typiquement <see cref="BitwardenVaultService"/>).</param>
    /// <param name="overwrite">Remplace les identifiants déjà présents (sinon : ignorés).</param>
    /// <param name="progress">Avancement en français, un message par item traité.</param>
    public async Task<VaultSyncReport> SyncAllFromAsync(
        IBitwardenVaultSource source,
        bool overwrite,
        IProgress<string>? progress = null,
        CancellationToken ct = default)
    {
        ArgumentNullException.ThrowIfNull(source);
        EnsureUnlocked();

        int imported = 0, updated = 0, skipped = 0, failed = 0;
        List<string> messages = [];

        progress?.Report("Synchronisation des identifiants du coffre tierce vers le coffre intégré…");
        IReadOnlyList<BitwardenListItem> items = await source.ListItemsAsync(null, ct).ConfigureAwait(false);

        foreach (BitwardenListItem item in items)
        {
            ct.ThrowIfCancellationRequested();
            try
            {
                BitwardenItemDetail detail = await source.GetItemAsync(item.Id, ct).ConfigureAwait(false);
                BitwardenCredential credential = new(
                    detail.Username,
                    detail.Password,
                    detail.Domain,
                    BitwardenReference.Format(detail.Id),
                    detail.Name);

                string label = "bw:" + (detail.Name.Length > 0 ? detail.Name : item.Name);
                string message;
                switch (ImportFrom(credential, overwrite))
                {
                    case VaultImportResult.Imported:
                        imported++;
                        message = $"« {label} » importé dans le coffre intégré.";
                        break;
                    case VaultImportResult.Updated:
                        updated++;
                        message = $"« {label} » mis à jour dans le coffre intégré.";
                        break;
                    default:
                        skipped++;
                        message = $"« {label} » déjà présent — ignoré (écrasement désactivé).";
                        break;
                }
                messages.Add(message);
                progress?.Report(message);
            }
            catch (OperationCanceledException)
            {
                throw;
            }
            catch (Exception ex)
            {
                failed++;
                string error = $"« {item.Name} » — import impossible : {ex.Message}";
                messages.Add(error);
                progress?.Report(error);
            }
        }

        string summary =
            $"Synchronisation terminée : {imported} importé(s), {updated} mis à jour, " +
            $"{skipped} ignoré(s), {failed} échec(s).";
        messages.Add(summary);
        progress?.Report(summary);
        return new VaultSyncReport(imported, updated, skipped, failed, messages);
    }

    /// <summary>
    /// Nom de l'item importé : « bw:&lt;nom&gt; » où le nom vient de l'item tierce
    /// (à défaut de sa référence, à défaut de l'identifiant).
    /// </summary>
    private static string BuildImportedName(BitwardenCredential credential)
    {
        string label = !string.IsNullOrWhiteSpace(credential.Name)
            ? credential.Name.Trim()
            : BitwardenReference.TryParse(credential.ItemRef, out string target)
                ? target
                : credential.Username?.Trim() ?? string.Empty;

        if (label.Length == 0)
            throw new VaultException(
                "Impossible de nommer l'identifiant importé : le nom de l'item tierce est absent.");

        return BitwardenReference.Prefix + label;
    }

    private void EnsureUnlocked()
    {
        if (_items == null)
            throw new VaultException("Le coffre est verrouillé.");
    }

    private void Persist()
    {
        if (_items == null || _masterPassword == null)
            throw new VaultException("Le coffre est verrouillé.");

        string json = JsonConvert.SerializeObject(_items, Formatting.None);
        AeadCryptographyProvider provider = new();
        string cipherText = provider.Encrypt(json, _masterPassword);

        Directory.CreateDirectory(Path.GetDirectoryName(VaultPath)!);
        File.WriteAllText(VaultPath, cipherText);
    }
}
