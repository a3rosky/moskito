using System.Text.Json;
using System.Text.Json.Serialization;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Styling;
using CommunityToolkit.Mvvm.ComponentModel;
using Moskito.Sync;

namespace Moskito;

/// <summary>
/// Mode de coffre d'identifiants : le coffre intégré de Moskito (<c>vault.enc</c>)
/// ou un coffre tierce (Bitwarden/Vaultwarden) interrogé via la CLI <c>bw</c>.
/// Sérialisé en texte dans les options (« Integrated » / « ThirdParty »).
/// </summary>
[JsonConverter(typeof(JsonStringEnumConverter))]
public enum VaultMode
{
    /// <summary>Coffre intégré de Moskito (vault.enc) — valeur par défaut.</summary>
    Integrated,

    /// <summary>Coffre tierce Bitwarden/Vaultwarden via la CLI officielle bw.</summary>
    ThirdParty
}

/// <summary>
/// Options de l'application, stockées dans ~/.config/Moskito/options.json.
/// Modifiables depuis la fenêtre Paramètres (page Application).
/// </summary>
public partial class AppOptions : ObservableObject
{
    private static AppOptions? _current;

    /// <summary>Options courantes (chargées une seule fois, partagées par toute l'app).</summary>
    public static AppOptions Current => _current ??= Load();

    /// <summary>Chemin du fichier d'options.</summary>
    public static string OptionsPath { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "Moskito", "options.json");

    // ----- Apparence -----

    /// <summary>Système, Clair ou Sombre.</summary>
    [ObservableProperty]
    public partial string Theme { get; set; } = "Système";

    // ----- Général -----

    [ObservableProperty]
    public partial bool ConfirmDelete { get; set; } = true;

    [ObservableProperty]
    public partial bool SaveOnExit { get; set; } = true;

    [ObservableProperty]
    public partial bool ShowQuickConnect { get; set; } = false;

    // ----- Onglets & panneaux -----

    /// <summary>Largeur maximale (px) du titre d'onglet avant troncature (200 = mRemoteNG).</summary>
    [ObservableProperty]
    public partial double TabTitleMaxWidth { get; set; } = 150;

    [ObservableProperty]
    public partial bool ShowConfigPanel { get; set; } = true;

    /// <summary>Affichage du panneau Connexions (mémorisé à la fermeture).</summary>
    [ObservableProperty]
    public partial bool ShowConnectionsPanel { get; set; } = true;

    /// <summary>Largeur du bandeau gauche (px) — mémorisée à la fermeture.</summary>
    [ObservableProperty]
    public partial double LeftPanelWidth { get; set; } = 340;

    /// <summary>Hauteur du panneau Session (px) — mémorisée, ajustable automatiquement.</summary>
    [ObservableProperty]
    public partial double SessionPanelHeight { get; set; } = 350;

    /// <summary>État déplié/replié de l'arbre : chemins des nœuds ouverts, séparés par « | ».</summary>
    [ObservableProperty]
    public partial string TreeExpandedState { get; set; } = string.Empty;

    // ----- Coffre -----

    [ObservableProperty]
    public partial bool LockVaultOnExit { get; set; } = false;

    /// <summary>
    /// Mode de coffre d'identifiants : <see cref="VaultMode.Integrated"/>
    /// (vault.enc, par défaut) ou <see cref="VaultMode.ThirdParty"/>
    /// (Bitwarden/Vaultwarden via la CLI bw).
    /// </summary>
    [ObservableProperty]
    public partial VaultMode VaultMode { get; set; } = VaultMode.Integrated;

    /// <summary>
    /// URL du serveur du coffre tierce (Vaultwarden/Bitwarden auto-hébergé),
    /// par exemple https://vault.demo.example — vide = Bitwarden cloud par défaut.
    /// </summary>
    [ObservableProperty]
    public partial string BwServerUrl { get; set; } = string.Empty;

    // ----- Synchro multi-machines -----

    /// <summary>
    /// Mode de synchronisation : Off, Server (serveur Moskito) ou Folder
    /// (dossier partagé). Null dans les options anciennes : le mode est alors
    /// dérivé de <see cref="SyncEnabled"/> (rétrocompatible). Modifiable à tout
    /// moment sans perte de données.
    /// </summary>
    [ObservableProperty]
    public partial SyncMode? SyncMode { get; set; } = null;

    /// <summary>
    /// Dossier partagé du mode Folder (Google Drive, Nextcloud, Syncthing, SMB…)
    /// où Moskito dépose les blobs chiffrés.
    /// </summary>
    [ObservableProperty]
    public partial string SyncFolder { get; set; } = string.Empty;

    /// <summary>Active la synchronisation de fond (offline-first) vers le serveur Moskito.</summary>
    [ObservableProperty]
    public partial bool SyncEnabled { get; set; } = false;

    /// <summary>URL du serveur de synchro (ex. http://127.0.0.1:5210 ou https://sync.demo.example).</summary>
    [ObservableProperty]
    public partial string SyncServerUrl { get; set; } = string.Empty;

    /// <summary>Jeton Bearer du serveur de synchro (stocké avec les options locales).</summary>
    [ObservableProperty]
    public partial string SyncToken { get; set; } = string.Empty;

    /// <summary>
    /// Mode effectif de synchronisation : explicite s'il est défini, sinon dérivé
    /// des anciennes options (SyncEnabled) — un ancien options.json sans
    /// « syncMode » continue de synchroniser via le serveur comme avant.
    /// </summary>
    [JsonIgnore]
    public global::Moskito.Sync.SyncMode EffectiveSyncMode =>
        SyncMode ?? (SyncEnabled ? global::Moskito.Sync.SyncMode.Server : global::Moskito.Sync.SyncMode.Off);

    // ----- Sérialisation -----

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        WriteIndented = true,
        DefaultIgnoreCondition = JsonIgnoreCondition.Never,
        // Les modes de synchro sont stockés en toutes lettres (« Server »,
        // « Folder »…) — un options.json reste lisible et rétrocompatible.
        Converters = { new JsonStringEnumConverter() }
    };

    private static AppOptions Load()
    {
        try
        {
            if (File.Exists(OptionsPath))
            {
                AppOptions? options = JsonSerializer.Deserialize<AppOptions>(File.ReadAllText(OptionsPath), JsonOptions);
                if (options != null) return options;
            }
        }
        catch
        {
            // Options illisibles : on repart des valeurs par défaut.
        }

        return new AppOptions();
    }

    public void Save()
    {
        try
        {
            string directory = Path.GetDirectoryName(OptionsPath)!;
            Directory.CreateDirectory(directory);
            File.WriteAllText(OptionsPath, ToJson());
        }
        catch
        {
            // Non fatal : les options ne sont pas critiques.
        }
    }

    /// <summary>Sérialise les options courantes (instantané utilisé pour l'annulation).</summary>
    public string ToJson() => JsonSerializer.Serialize(this, JsonOptions);

    /// <summary>Restaure les options depuis un instantané (bouton Annuler de Paramètres).</summary>
    public void RestoreFrom(string json)
    {
        try
        {
            AppOptions? previous = JsonSerializer.Deserialize<AppOptions>(json, JsonOptions);
            if (previous == null) return;

            Theme = previous.Theme;
            ConfirmDelete = previous.ConfirmDelete;
            SaveOnExit = previous.SaveOnExit;
            ShowQuickConnect = previous.ShowQuickConnect;
            TabTitleMaxWidth = previous.TabTitleMaxWidth;
            ShowConfigPanel = previous.ShowConfigPanel;
            LockVaultOnExit = previous.LockVaultOnExit;
            VaultMode = previous.VaultMode;
            BwServerUrl = previous.BwServerUrl;
            SyncEnabled = previous.SyncEnabled;
            SyncMode = previous.SyncMode;
            SyncFolder = previous.SyncFolder;
            SyncServerUrl = previous.SyncServerUrl;
            SyncToken = previous.SyncToken;
        }
        catch
        {
            // Instantané illisible : on garde les valeurs en cours.
        }
    }

    /// <summary>Applique le thème choisi à l'application (immédiat).</summary>
    public void ApplyTheme()
    {
        if (Application.Current == null) return;
        Application.Current.RequestedThemeVariant = Theme switch
        {
            "Clair" => ThemeVariant.Light,
            "Sombre" => ThemeVariant.Dark,
            _ => ThemeVariant.Default
        };
    }

    public static readonly string[] ThemeNames = ["Système", "Clair", "Sombre"];
}
