using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Platform.Storage;
using mRemoteNG.Connection;
using Moskito.ViewModels;

namespace Moskito.Views;

public partial class MainWindow : Window
{
    public MainWindow()
    {
        InitializeComponent();
        ConnectionTree.ContainerPrepared += OnTreeContainerPrepared;

        DataContextChanged += (_, _) => WireViewModel();

        // Guide de premier démarrage (rejouable via Aide → Guide de démarrage).
        Opened += (_, _) =>
        {
            if (!TourState.IsDone && DataContext is MainViewModel vm)
                new TourWindow(vm).ShowDialog(this);
        };
    }

    private void WireViewModel()
    {
        if (DataContext is not MainViewModel vm || vm.EditRequestor != null) return;

        // Disposition : les panneaux masquables (✅ des barres de titre) modifient la grille.
        vm.PropertyChanged -= OnViewModelPropertyChanged;
        vm.PropertyChanged += OnViewModelPropertyChanged;
        ApplyPanelLayout();
        RestoreLayoutOnce(vm);

        // Le panneau Session s'ajuste en hauteur à son contenu (ouverture/fermeture
        // de session) ; la taille reste ensuite modifiable à la souris.
        vm.SessionInfo.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(SessionInfoViewModel.DesiredHeight))
                ApplySessionHeight();
        };

        // Édition en popup (menu contextuel / bouton ✎ / après ajout).
        vm.EditRequestor = target =>
        {
            var window = new EditWindow(target, vm);
            window.Closed += (_, _) => vm.RefreshSelectedNode();
            window.ShowDialog(this);
        };

        // Demande de mot de passe (fichier sans mot de passe pour ce protocole).
        vm.PasswordRequestor = async target =>
        {
            var dialog = new PasswordPromptWindow
            {
                Target = $"{target.Name} — {target.Hostname}:{target.Port} ({target.Protocol})"
            };
            return await dialog.ShowDialog<string?>(this);
        };

        // Mot de passe maître du coffre (création/déverrouillage).
        vm.MasterPasswordRequestor = async (target, message) =>
        {
            var dialog = new PasswordPromptWindow { Target = target, Message = message };
            return await dialog.ShowDialog<string?>(this);
        };

        // Confirmation avant suppression.
        vm.ConfirmRequestor = async (title, message) =>
        {
            var dialog = new ConfirmWindow(title, message);
            return await dialog.ShowDialog<bool>(this);
        };
    }

    /// <summary>Étend automatiquement les nœuds au moment de leur réalisation.</summary>
    private static void OnTreeContainerPrepared(object? sender, ContainerPreparedEventArgs e)
    {
        if (e.Container is not TreeViewItem item) return;
        // L'assignation doit avoir lieu APRÈS la préparation interne du TreeView,
        // sinon elle est écrasée (d'où le dispatcher).
        Avalonia.Threading.Dispatcher.UIThread.Post(() =>
        {
            item.IsExpanded = item.DataContext is ConnectionNodeViewModel node
                ? node.IsExpanded
                : true;
        }, Avalonia.Threading.DispatcherPriority.Loaded);
    }

    private MainViewModel? ViewModel => DataContext as MainViewModel;

    // ----- Menu contextuel (ouverture explicite : l'auto-ouverture Avalonia ne se
    //       déclenche pas avec tous les envois d'événements X11) -----

    private void OnTreePointerReleased(object? sender, PointerReleasedEventArgs e)
    {
        if (e.InitialPressMouseButton == MouseButton.Right)
            OpenContextMenu(ConnectionTree, e);
    }

    private void OnTabsPointerReleased(object? sender, PointerReleasedEventArgs e)
    {
        if (e.InitialPressMouseButton == MouseButton.Right)
            OpenContextMenu(SessionTabs, e);
    }

    private static void OpenContextMenu(Control control, PointerReleasedEventArgs e)
    {
        ContextMenu? menu = control.ContextMenu;
        if (menu == null || menu.IsOpen) return;

        // Position au pointeur, dans le repère du contrôle.
        var point = e.GetPosition(control);
        menu.PlacementTarget = control;
        menu.PlacementRect = new Avalonia.Rect(point, new Avalonia.Size(1, 1));
        menu.Open();
    }

    // ----- Arbre -----

    /// <summary>Double-clic sur un nœud : ouvre la connexion dans un onglet.</summary>
    private async void OnTreeDoubleTapped(object? sender, TappedEventArgs e)
    {
        MainViewModel? vm = ViewModel;
        if (vm?.SelectedNode == null || vm.SelectedNode.IsContainer) return;
        await vm.OpenConnectionAsync(vm.SelectedNode.Source);
    }

    // ----- Menu contextuel de l'arbre -----

    private void OnCtxOpen(object? sender, RoutedEventArgs e)
    {
        MainViewModel? vm = ViewModel;
        if (vm?.SelectedNode is { IsContainer: false }) vm.ConnectSelectedCommand.Execute(null);
    }

    private void OnCtxEdit(object? sender, RoutedEventArgs e) => ViewModel?.EditNodeCommand.Execute(null);
    private void OnCtxAddConnection(object? sender, RoutedEventArgs e) => ViewModel?.AddConnectionCommand.Execute(null);
    private void OnCtxAddFolder(object? sender, RoutedEventArgs e) => ViewModel?.AddFolderCommand.Execute(null);
    private void OnCtxDuplicate(object? sender, RoutedEventArgs e) => ViewModel?.DuplicateNodeCommand.Execute(null);
    private void OnCtxDelete(object? sender, RoutedEventArgs e) => ViewModel?.DeleteNodeCommand.Execute(null);

    // ----- Menu contextuel des onglets -----

    private void OnCtxCloseTab(object? sender, RoutedEventArgs e) => ViewModel?.CloseSelectedTabCommand.Execute(null);
    private void OnCtxCloseOtherTabs(object? sender, RoutedEventArgs e) => ViewModel?.CloseOtherTabsCommand.Execute(null);

    // ----- Boutons de la barre d'outils -----

    private void OnAddConnectionClick(object? sender, RoutedEventArgs e) => ViewModel?.AddConnectionCommand.Execute(null);
    private void OnAddFolderClick(object? sender, RoutedEventArgs e) => ViewModel?.AddFolderCommand.Execute(null);
    private void OnEditClick(object? sender, RoutedEventArgs e) => ViewModel?.EditNodeCommand.Execute(null);
    private void OnDeleteClick(object? sender, RoutedEventArgs e) => ViewModel?.DeleteNodeCommand.Execute(null);

    // ----- Fichier -----

    private async void OnOpenClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = "Ouvrir un fichier de connexions",
            AllowMultiple = false,
            FileTypeFilter = new[]
            {
                new FilePickerFileType("Fichiers de connexions XML") { Patterns = new[] { "*.xml" } },
                FilePickerFileTypes.All
            }
        });

        if (files.Count > 0 && files[0].TryGetLocalPath() is string path)
            ViewModel.ImportFromFile(path);
    }

    private async void OnImportCsvClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var files = await StorageProvider.OpenFilePickerAsync(new FilePickerOpenOptions
        {
            Title = "Importer un fichier CSV (Remote Desktop Manager, mRemoteNG, RustConn)",
            AllowMultiple = false,
            FileTypeFilter = new[]
            {
                new FilePickerFileType("Fichiers CSV") { Patterns = new[] { "*.csv" } },
                FilePickerFileTypes.All
            }
        });

        if (files.Count > 0 && files[0].TryGetLocalPath() is string path)
            ViewModel.ImportFromCsv(path);
    }

    private async void OnSaveAsClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var file = await StorageProvider.SaveFilePickerAsync(new FilePickerSaveOptions
        {
            Title = "Enregistrer le fichier de connexions",
            SuggestedFileName = "connections.xml",
            FileTypeChoices = new[]
            {
                new FilePickerFileType("Fichiers de connexions XML") { Patterns = new[] { "*.xml" } }
            }
        });

        if (file != null && file.TryGetLocalPath() is string path)
            ViewModel.SaveAs(path);
    }

    private void OnQuitClick(object? sender, RoutedEventArgs e)
    {
        // L'enregistrement et la fermeture des sessions ont lieu dans OnClosing
        // (identiques à la fermeture par la croix de la fenêtre).
        Close();
    }

    private void OnVaultClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var window = new VaultWindow(ViewModel);
        window.ShowDialog(this);
    }

    private void OnAboutClick(object? sender, RoutedEventArgs e)
    {
        ViewModel?.SaveCommand.Execute(null); // on ne perd pas le travail en cours
        var dialog = new AboutWindow { DataContext = ViewModel };
        dialog.ShowDialog(this);
    }

    private void OnTourClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel != null) new TourWindow(ViewModel).ShowDialog(this);
    }

    // ----- Disposition des panneaux (barres de titre ✕ / menu Affichage) -----

    private readonly GridLength _savedLeftWidth = new(340);
    private GridLength _previousLeftWidth = new(340);

    private void OnViewModelPropertyChanged(object? sender, System.ComponentModel.PropertyChangedEventArgs e)
    {
        if (e.PropertyName is nameof(MainViewModel.IsConnectionsPanelVisible)
            or nameof(MainViewModel.IsConfigPanelVisible)
            or nameof(MainViewModel.IsQuickConnectVisible))
        {
            ApplyPanelLayout();
        }
    }

    /// <summary>
    /// Applique la visibilité des panneaux : lignes de grille à 0 px (l'élément invisible
    /// n'occupe aucune place) et séparateurs masqués avec le panneau qu'ils délimitent.
    /// </summary>
    private void ApplyPanelLayout()
    {
        if (DataContext is not MainViewModel vm) return;

        bool tree = vm.IsConnectionsPanelVisible;
        bool config = vm.IsConfigPanelVisible;

        // Bandeau Connexions (pleine hauteur) / panneau Config (350 px par défaut).
        LeftColumns.RowDefinitions[0].Height = tree ? new GridLength(1, GridUnitType.Star) : new GridLength(0);
        LeftColumns.RowDefinitions[1].Height = tree && config ? new GridLength(3) : new GridLength(0);
        LeftColumns.RowDefinitions[2].Height = !config ? new GridLength(0)
            : tree ? new GridLength(350) : new GridLength(1, GridUnitType.Star);

        ConnectionsRow.IsVisible = tree;
        ConfigRow.IsVisible = config;
        LeftHorizontalSplitter.IsVisible = tree && config;

        // Séparateur vertical : masqué si les deux panneaux de gauche le sont.
        bool anyLeft = tree || config;
        LeftVerticalSplitter.IsVisible = anyLeft;
        if (anyLeft)
        {
            if (_previousLeftWidth.Value > 0)
                MainGrid.ColumnDefinitions[0].Width = _previousLeftWidth;
        }
        else
        {
            if (MainGrid.ColumnDefinitions[0].Width.Value > 0)
                _previousLeftWidth = MainGrid.ColumnDefinitions[0].Width;
            MainGrid.ColumnDefinitions[0].Width = new GridLength(0);
        }
    }

    private void OnHideConnectionsClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel != null) ViewModel.IsConnectionsPanelVisible = false;
    }

    // ----- Mémoire de disposition (restaurée au démarrage, écrite à la fermeture) -----

    private bool _layoutRestored;

    /// <summary>
    /// Une seule fois : restaure la largeur du bandeau, la hauteur du panneau
    /// Session et l'état déplié/replié de l'arbre mémorisés à la fermeture.
    /// </summary>
    private void RestoreLayoutOnce(MainViewModel vm)
    {
        if (_layoutRestored) return;
        _layoutRestored = true;

        AppOptions options = AppOptions.Current;
        if (options.LeftPanelWidth is > 150 and < 1200)
        {
            _previousLeftWidth = new GridLength(options.LeftPanelWidth);
            MainGrid.ColumnDefinitions[0].Width = _previousLeftWidth;
        }
        if (options.SessionPanelHeight is > 120 and < 1200)
            LeftColumns.RowDefinitions[2].Height = new GridLength(options.SessionPanelHeight);

        vm.ApplyExpandedState(options.TreeExpandedState);
    }

    /// <summary>Ajuste la hauteur du panneau Session à son contenu (borné par la fenêtre).</summary>
    private void ApplySessionHeight()
    {
        if (DataContext is not MainViewModel vm || !vm.IsConfigPanelVisible) return;
        double max = Math.Max(240, Bounds.Height * 0.55);
        double height = Math.Clamp(vm.SessionInfo.DesiredHeight, 200, max);
        LeftColumns.RowDefinitions[2].Height = new GridLength(height);
    }

    /// <summary>Écrit la disposition courante dans les options (appelé à la fermeture).</summary>
    private void SaveLayout()
    {
        if (DataContext is not MainViewModel vm) return;
        AppOptions options = AppOptions.Current;
        options.LeftPanelWidth = MainGrid.ColumnDefinitions[0].Width.Value;
        options.SessionPanelHeight = LeftColumns.RowDefinitions[2].Height.Value;
        options.ShowConnectionsPanel = vm.IsConnectionsPanelVisible;
        options.ShowConfigPanel = vm.IsConfigPanelVisible;
        options.ShowQuickConnect = vm.IsQuickConnectVisible;
        options.TreeExpandedState = vm.CollectExpandedState();
        options.Save();
    }

    private void OnHideConfigClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel != null) ViewModel.IsConfigPanelVisible = false;
    }

    private void OnResetLayoutClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        ViewModel.IsConnectionsPanelVisible = true;
        ViewModel.IsConfigPanelVisible = true;
        ViewModel.IsQuickConnectVisible = true;
        _previousLeftWidth = _savedLeftWidth;
        MainGrid.ColumnDefinitions[0].Width = _savedLeftWidth;
        LeftColumns.RowDefinitions[2].Height = new GridLength(350);
        ViewModel.StatusText = "Disposition réinitialisée.";
    }

    // ----- Barre d'outils du panneau Connexions -----

    private void OnExpandAllClick(object? sender, RoutedEventArgs e) => ViewModel?.ExpandAllCommand.Execute(null);
    private void OnCollapseAllClick(object? sender, RoutedEventArgs e) => ViewModel?.CollapseAllCommand.Execute(null);

    // ----- Connexion rapide -----

    private void OnQuickConnectClick(object? sender, RoutedEventArgs e) => ViewModel?.QuickConnectCommand.Execute(null);

    private async void OnQuickConnectKeyDown(object? sender, KeyEventArgs e)
    {
        if (e.Key != Key.Enter || ViewModel == null) return;
        e.Handled = true;
        await ViewModel.QuickConnectCommand.ExecuteAsync(null);
    }

    // ----- Paramètres (propriétés complètes + options) -----

    private async void OnSettingsClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var window = new SettingsWindow(ViewModel, SettingsWindow.Section.Properties);
        await window.ShowDialog(this);
    }

    private async void OnSettingsAppClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel == null) return;
        var window = new SettingsWindow(ViewModel, SettingsWindow.Section.Options);
        await window.ShowDialog(this);
    }

    private void OnRefreshConfigClick(object? sender, RoutedEventArgs e) => ViewModel?.RefreshSelectedNode();

    // ----- Fermeture de la fenêtre -----

    protected override void OnClosing(WindowClosingEventArgs e)
    {
        base.OnClosing(e);

        // La disposition (panneaux, largeurs, état de l'arbre) se mémorise
        // systématiquement, indépendamment de l'enregistrement des connexions.
        SaveLayout();

        AppOptions options = AppOptions.Current;
        if (options.SaveOnExit) ViewModel?.SaveCommand.Execute(null);
        if (options.LockVaultOnExit && ViewModel != null && ViewModel.Vault.IsUnlocked)
            ViewModel.Vault.Lock();
        ViewModel?.CloseAllTabs();
    }
}
