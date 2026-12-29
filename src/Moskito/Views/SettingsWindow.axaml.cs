using System.Linq;
using Avalonia.Controls;
using Avalonia.Interactivity;
using Moskito.ViewModels;

namespace Moskito.Views;

/// <summary>
/// Fenêtre Paramètres : liste de pages à gauche (façon Options de mRemoteNG) —
/// propriétés complètes du nœud sélectionné par catégorie + options de l'application.
/// </summary>
public partial class SettingsWindow : Window
{
    /// <summary>Section ouverte à l'appel : propriétés de la connexion ou options.</summary>
    public enum Section
    {
        Properties,
        Options
    }

    private readonly MainViewModel _main;
    private readonly SettingsViewModel _vm;
    private SettingsPageViewModel? _currentPage;
    private readonly string _optionsSnapshot;

    /// <summary>Constructeur minimal exigé par le chargeur XAML (aperçu/design).</summary>
    public SettingsWindow()
        : this(new MainViewModel(), Section.Options)
    {
    }

    public SettingsWindow(MainViewModel main, Section section)
    {
        InitializeComponent();        _main = main;
        _vm = new SettingsViewModel(main);
        DataContext = _vm;

        // Instantané des options pour l'annulation (Annuler restaure l'état d'ouverture).
        _optionsSnapshot = _vm.Options.ToJson();

        // Le thème s'applique immédiatement pendant la navigation.
        _vm.Options.PropertyChanged += (_, e) =>
        {
            if (e.PropertyName == nameof(AppOptions.Theme)) _vm.Options.ApplyTheme();
        };

        SettingsPageViewModel? first = section == Section.Options
            ? _vm.Pages.FirstOrDefault(p => p.OptionKey == "General")
            : _vm.Pages.FirstOrDefault(p => p.Category != null)
              ?? _vm.Pages.FirstOrDefault(p => p.OptionKey == "General");

        if (first != null) ShowPage(first);
    }

    // ----- Navigation entre pages -----

    private void OnPageClick(object? sender, RoutedEventArgs e)
    {
        // Repli DataContext : le Tag lié ({Binding} chemin vide) peut rester nul
        // silencieusement — le DataContext du bouton EST la page du template.
        if (sender is not Button button) return;
        SettingsPageViewModel? page = button.Tag as SettingsPageViewModel
            ?? button.DataContext as SettingsPageViewModel;
        if (page == null) return;
        ShowPage(page);
    }

    private void ShowPage(SettingsPageViewModel page)
    {
        if (_currentPage != null) _currentPage.IsSelected = false;
        _currentPage = page;
        page.IsSelected = true;

        bool isPropertyPage = page.Category != null;

        PropertiesPanel.IsVisible = isPropertyPage;
        GeneralPanel.IsVisible = page.OptionKey == "General";
        AppearancePanel.IsVisible = page.OptionKey == "Appearance";
        TabsPanelsPanel.IsVisible = page.OptionKey == "TabsPanels";
        VaultPanel.IsVisible = page.OptionKey == "Vault";
        SyncPanel.IsVisible = page.OptionKey == "Sync";
        AdvancedPanel.IsVisible = page.OptionKey == "Advanced";

        if (isPropertyPage) LoadCategory(page.Category!);
    }

    /// <summary>Remplit le volet droit avec toutes les propriétés de la catégorie choisie.</summary>
    private void LoadCategory(string category)
    {
        ConnectionNodeViewModel? node = _main.SelectedNode;
        PropertiesHeader.Text = node == null
            ? $"Aucun nœud sélectionné — {category}"
            : $"{node.Name} — {category}";

        if (node == null)
        {
            PropertiesList.ItemsSource = null;
            return;
        }

        List<PropertyItemViewModel> items = PropertyItemViewModel.BuildFor(node.Source)
            .Where(p => p.Category == category)
            .ToList();

        foreach (PropertyItemViewModel item in items)
        {
            item.ValueChanged += () => _main.IsModified = true;
            if (item.PropertyName == nameof(mRemoteNG.Connection.ConnectionInfo.Name))
                item.ValueChanged += node.RaiseChanged;
        }

        PropertiesList.ItemsSource = items;
    }

    // ----- Boutons -----

    private void OnApply(object? sender, RoutedEventArgs e)
    {
        _vm.CommitOptions();
        _vm.Options.ApplyTheme();
        _main.RefreshSelectedNode();
    }

    private void OnOk(object? sender, RoutedEventArgs e)
    {
        OnApply(sender, e);
        Close();
    }

    private void OnCancel(object? sender, RoutedEventArgs e)
    {
        // Restauration des options ; les propriétés déjà éditées restent éditées
        // (elles sont modifiées en direct, comme dans le panneau Config).
        _vm.Options.RestoreFrom(_optionsSnapshot);
        _vm.Options.ApplyTheme();
        _main.RefreshSelectedNode();
        Close();
    }

    // ----- Raccourcis de la page Coffre -----

    private void OnManageVault(object? sender, RoutedEventArgs e)
    {
        var window = new VaultWindow(_main);
        window.ShowDialog(this);
    }

    private void OnLockVault(object? sender, RoutedEventArgs e) => _main.LockVaultCommand.Execute(null);

    /// <summary>Désabonnement des événements de synchro à la fermeture (toutes voies : OK, Annuler, ✕).</summary>
    protected override void OnClosed(EventArgs e)
    {
        _vm.Detach();
        base.OnClosed(e);
    }
}
