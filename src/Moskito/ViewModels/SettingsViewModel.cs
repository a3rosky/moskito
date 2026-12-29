using System.Collections.ObjectModel;
using Avalonia.Threading;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using Moskito.Sync;

namespace Moskito.ViewModels;

/// <summary>Entrée de la liste de gauche de la fenêtre Paramètres (en-tête de section ou page).</summary>
public partial class SettingsPageViewModel : ViewModelBase
{
    /// <summary>Vrai pour les titres de section (« Connexion sélectionnée », « Application »).</summary>
    public bool IsHeader { get; init; }

    public string Title { get; init; } = string.Empty;

    /// <summary>Catégorie de propriétés éditée par cette page (Display, Connection, Protocol…).</summary>
    public string? Category { get; init; }

    /// <summary>Page d'options d'application : General, Appearance, TabsPanels, Vault, Advanced.</summary>
    public string? OptionKey { get; init; }

    /// <summary>Page affichée dans le volet droit (surlignage dans la liste).</summary>
    [ObservableProperty]
    public partial bool IsSelected { get; set; }
}

/// <summary>
/// Fenêtre Paramètres : liste de pages à gauche (propriétés complètes du nœud sélectionné
/// + options de l'application), façon boîte Options de mRemoteNG.
/// </summary>
public partial class SettingsViewModel : ViewModelBase
{
    public MainViewModel Main { get; }

    public AppOptions Options => AppOptions.Current;

    public ObservableCollection<SettingsPageViewModel> Pages { get; } = [];

    public string[] ThemeNames => AppOptions.ThemeNames;

    /// <summary>Chemin du fichier de connexions (page Avancé).</summary>
    public string ConnectionsFilePath => PathDisplay.Shorten(MainViewModel.ConnectionsFilePath);

    /// <summary>Chemin du coffre (pages Coffre / Avancé).</summary>
    public string VaultPath => PathDisplay.Shorten(Security.VaultService.VaultPath);

    // ----- Coffre : mode intégré vs tierce (Bitwarden / Vaultwarden) -----

    /// <summary>Choix du mode de coffre affiché dans la page Coffre.</summary>
    public string[] VaultModeNames { get; } =
        ["Coffre intégré Moskito (fichier chiffré local)", "Coffre tierce (Bitwarden / Vaultwarden)"];

    public int VaultModeIndex
    {
        get => Options.VaultMode == VaultMode.ThirdParty ? 1 : 0;
        set
        {
            Options.VaultMode = value == 1 ? VaultMode.ThirdParty : VaultMode.Integrated;
            OnPropertyChanged();
            OnPropertyChanged(nameof(IsThirdPartyVault));
        }
    }

    public bool IsThirdPartyVault => Options.VaultMode == VaultMode.ThirdParty;

    [ObservableProperty]
    public partial string BwServerInput { get; set; } = string.Empty;

    [ObservableProperty]
    public partial string BwStatusText { get; set; } = string.Empty;

    [ObservableProperty]
    public partial bool BwBusy { get; set; }

    /// <summary>Installe la CLI bw si absente (téléchargement officiel vérifié).</summary>
    [RelayCommand]
    private async Task BwInstallAsync()
    {
        if (BwBusy) return;
        BwBusy = true;
        BwStatusText = "Installation en cours…";
        try
        {
            var progress = new Progress<string>(m => BwStatusText = m);
            var result = await Main.Bitwarden.EnsureCliInstalledAsync(progress);
            BwStatusText = result.Success
                ? $"CLI installée : {PathDisplay.Shorten(result.CliPath)} ({result.Method})."
                : "Échec de l'installation automatique — " +
                  string.Join(" ", result.ManualInstructions.Take(2));
        }
        catch (Exception ex)
        {
            BwStatusText = $"Erreur : {ex.Message}";
        }
        finally
        {
            BwBusy = false;
        }
    }

    /// <summary>Teste la connexion au coffre tierce (CLI, serveur, compte, verrou).</summary>
    [RelayCommand]
    private async Task BwTestAsync()
    {
        if (BwBusy) return;
        BwBusy = true;
        BwStatusText = "Test de connexion…";
        try
        {
            var report = await Main.Bitwarden.TestConnectionAsync();
            BwStatusText = string.Join(" ", report.Messages);
        }
        catch (Exception ex)
        {
            BwStatusText = $"Erreur : {ex.Message}";
        }
        finally
        {
            BwBusy = false;
        }
    }

    /// <summary>Applique l'URL du serveur tierce (Vaultwarden) ou revient au cloud.</summary>
    [RelayCommand]
    private async Task BwApplyServerAsync()
    {
        if (BwBusy) return;
        BwBusy = true;
        try
        {
            string url = (BwServerInput ?? string.Empty).Trim();
            if (url.Length == 0)
            {
                await Main.Bitwarden.ResetServerAsync();
                BwStatusText = $"Serveur par défaut appliqué : {await Main.Bitwarden.GetServerAsync()}";
            }
            else
            {
                BwStatusText = $"Serveur appliqué : {await Main.Bitwarden.SetServerAsync(url)}";
            }
        }
        catch (Exception ex)
        {
            BwStatusText = $"Erreur : {ex.Message}";
        }
        finally
        {
            BwBusy = false;
        }
    }

    /// <summary>Copie les identifiants du coffre tierce vers le coffre intégré (optionnel).</summary>
    [RelayCommand]
    private async Task BwSyncToIntegratedAsync()
    {
        if (BwBusy) return;
        BwBusy = true;
        BwStatusText = "Synchronisation vers le coffre intégré…";
        try
        {
            var progress = new Progress<string>(m => BwStatusText = m);
            var report = await Main.Vault.SyncAllFromAsync(Main.Bitwarden, overwrite: false, progress);
            BwStatusText = $"Terminé : {report.Imported} importé(s), {report.Updated} mis à jour, " +
                           $"{report.Skipped} ignoré(s), {report.Failed} échec(s).";
        }
        catch (Exception ex)
        {
            BwStatusText = $"Erreur : {ex.Message}";
        }
        finally
        {
            BwBusy = false;
        }
    }

    /// <summary>Chemin des options (page Avancé).</summary>
    public string OptionsPath => PathDisplay.Shorten(AppOptions.OptionsPath);

    /// <summary>
    /// Saisie de la largeur maximale d'onglet (NumericUpDown travaille en decimal,
    /// les options en double pour être directement exploitables par MaxWidth).
    /// </summary>
    [ObservableProperty]
    public partial decimal TabTitleMaxWidthInput { get; set; }

    // ----- Page Synchro -----

    /// <summary>Modes de synchronisation proposés (désactivé / serveur / dossier partagé).</summary>
    public string[] SyncModeNames { get; } =
    [
        "Désactivé",
        "Serveur Moskito (auto-hébergé)",
        "Dossier partagé (Drive, Nextcloud, Syncthing…)"
    ];

    /// <summary>Mode sélectionné — mémorise le choix et reconfigure le moteur.</summary>
    public int SyncModeIndex
    {
        get => Options.EffectiveSyncMode switch
        {
            SyncMode.Server => 1,
            SyncMode.Folder => 2,
            _ => 0
        };
        set
        {
            Options.SyncMode = value switch
            {
                1 => SyncMode.Server,
                2 => SyncMode.Folder,
                _ => SyncMode.Off
            };
            Options.SyncEnabled = value != 0; // compatibilité de l'ancien format
            OnPropertyChanged();
            OnPropertyChanged(nameof(IsSyncServerMode));
            OnPropertyChanged(nameof(IsSyncFolderMode));
            SyncService.Instance.ApplyOptions();
        }
    }

    public bool IsSyncServerMode => SyncModeIndex == 1;

    public bool IsSyncFolderMode => SyncModeIndex == 2;

    /// <summary>Dossier partagé de synchronisation (affiché via PathDisplay dans l'UI).</summary>
    [ObservableProperty]
    public partial string SyncFolderInput { get; set; } = string.Empty;

    /// <summary>Applique le dossier partagé saisi (ou le parcours de dossier).</summary>
    [RelayCommand]
    private void ApplySyncFolder()
    {
        string folder = (SyncFolderInput ?? string.Empty).Trim();
        if (folder.Length == 0)
        {
            SyncStatusText = "Saisissez un dossier partagé (ex. un dossier Drive ou Nextcloud).";
            return;
        }
        Options.SyncFolder = folder;
        SyncService.Instance.ApplyOptions();
        Options.Save();
        SyncStatusText = $"Dossier partagé appliqué : {PathDisplay.Shorten(folder)}";
    }

    /// <summary>Phrase secrète de synchro (ou mdp maître) : en mémoire seulement, jamais persistée.</summary>
    [ObservableProperty]
    public partial string SyncSecretInput { get; set; } = string.Empty;

    /// <summary>Statut de synchro en direct (Idle, Syncing, Offline, Conflict, Error).</summary>
    [ObservableProperty]
    public partial string SyncStatusText { get; set; } = string.Empty;

    /// <summary>Message détaillé du dernier changement d'état.</summary>
    [ObservableProperty]
    public partial string SyncDetailText { get; set; } = string.Empty;

    /// <summary>Date de dernière synchro réussie.</summary>
    [ObservableProperty]
    public partial string SyncLastSyncText { get; set; } = string.Empty;

    /// <summary>Fichiers de conflit récents (copies locales conservées).</summary>
    [ObservableProperty]
    public partial string SyncConflictsText { get; set; } = string.Empty;

    /// <summary>Entête du volet droit (nœud + catégorie affichés).</summary>
    [ObservableProperty]
    public partial string ContentHeader { get; set; } = string.Empty;

    public SettingsViewModel(MainViewModel main)
    {
        Main = main;
        TabTitleMaxWidthInput = (decimal)Options.TabTitleMaxWidth;
        SyncFolderInput = Options.SyncFolder ?? string.Empty;
        BuildPages();

        // Statut de synchro en direct (les événements viennent d'une tâche de fond).
        SyncService.Instance.StateChanged += OnSyncStateChanged;
        ApplySyncState(SyncService.Instance.Current);
    }

    /// <summary>Écrit les options dans le fichier (appelé par OK / Appliquer).</summary>
    public void CommitOptions()
    {
        Options.TabTitleMaxWidth = (double)TabTitleMaxWidthInput;
        Options.Save();

        // Reconfigure le moteur de synchro (URL, jeton, activation) sans redémarrage.
        SyncService.Instance.ApplyOptions();
    }

    /// <summary>Se désabonne des événements de synchro (à appeler à la fermeture de la fenêtre).</summary>
    public void Detach() => SyncService.Instance.StateChanged -= OnSyncStateChanged;

    // ----- Commandes de la page Synchro -----

    /// <summary>« Synchroniser maintenant » : force un passage complet.</summary>
    [RelayCommand]
    private async Task SyncNowAsync()
    {
        if (!Options.SyncEnabled)
        {
            SyncDetailText = "Activez d'abord la synchronisation, puis Appliquer.";
            return;
        }

        if (SyncSecretInput.Length > 0) SyncService.Instance.SetSecret(SyncSecretInput);
        try
        {
            await SyncService.Instance.SyncNowAsync();
            ApplySyncState(SyncService.Instance.Current);
        }
        catch (Exception ex)
        {
            SyncDetailText = ex.Message;
        }
    }

    /// <summary>« Importer l'état distant » : applique le distant en local (copies locales conservées).</summary>
    [RelayCommand]
    private async Task ImportRemoteAsync()
    {
        if (!Options.SyncEnabled)
        {
            SyncDetailText = "Activez d'abord la synchronisation, puis Appliquer.";
            return;
        }

        if (SyncSecretInput.Length > 0) SyncService.Instance.SetSecret(SyncSecretInput);
        try
        {
            await SyncService.Instance.ImportRemoteAsync();
            ApplySyncState(SyncService.Instance.Current);
        }
        catch (Exception ex)
        {
            SyncDetailText = ex.Message;
        }
    }

    /// <summary>« Appliquer la phrase secrète » : mémorise le secret (jamais écrit sur le disque).</summary>
    [RelayCommand]
    private void ApplySyncSecret()
    {
        SyncService.Instance.SetSecret(SyncSecretInput);
        SyncDetailText = SyncSecretInput.Length > 0
            ? "Secret de synchro mémorisé pour cette session (jamais enregistré sur le disque)."
            : "Secret de synchro effacé.";
    }

    private void OnSyncStateChanged(object? sender, SyncStateInfo info) =>
        Dispatcher.UIThread.Post(() => ApplySyncState(info));

    private void ApplySyncState(SyncStateInfo info)
    {
        SyncStatusText = info.Status switch
        {
            SyncStatus.Idle => "Inactif / à jour",
            SyncStatus.Syncing => "Synchronisation…",
            SyncStatus.Offline => "Hors ligne",
            SyncStatus.Conflict => "Conflit",
            SyncStatus.Error => "Erreur",
            _ => info.Status.ToString()
        };
        SyncDetailText = info.Message;
        SyncLastSyncText = info.LastSyncUtc is DateTime utc
            ? utc.ToLocalTime().ToString("dd/MM/yyyy HH:mm:ss")
            : "jamais";
        SyncConflictsText = info.Conflicts.Count == 0 ? "aucun" : string.Join(", ", info.Conflicts);
    }

    private void BuildPages()
    {
        Pages.Clear();

        Pages.Add(new SettingsPageViewModel { IsHeader = true, Title = "Connexion sélectionnée" });

        ConnectionNodeViewModel? node = Main.SelectedNode;
        if (node == null)
        {
            Pages.Add(new SettingsPageViewModel { Title = "(aucun nœud sélectionné)" });
        }
        else
        {
            // Une page par catégorie de propriétés, dans l'ordre du PropertyGrid
            // WinForms (catégories les plus tabulées en premier — voir CategoryRank).
            foreach (IGrouping<string, PropertyItemViewModel> group in
                         PropertyItemViewModel.BuildFor(node.Source)
                             .GroupBy(p => p.Category)
                             .OrderByDescending(g => g.Max(p => p.CategoryRank)))
            {
                Pages.Add(new SettingsPageViewModel { Title = group.Key, Category = group.Key });
            }
        }

        Pages.Add(new SettingsPageViewModel { IsHeader = true, Title = "Application" });
        Pages.Add(new SettingsPageViewModel { Title = "Général", OptionKey = "General" });
        Pages.Add(new SettingsPageViewModel { Title = "Apparence", OptionKey = "Appearance" });
        Pages.Add(new SettingsPageViewModel { Title = "Onglets & panneaux", OptionKey = "TabsPanels" });
        Pages.Add(new SettingsPageViewModel { Title = "Coffre", OptionKey = "Vault" });
        Pages.Add(new SettingsPageViewModel { Title = "Synchro", OptionKey = "Sync" });
        Pages.Add(new SettingsPageViewModel { Title = "Avancé", OptionKey = "Advanced" });
    }
}
