using Avalonia.Controls;
using Avalonia.Interactivity;
using mRemoteNG.Connection;
using Moskito.ViewModels;

namespace Moskito.Views;

/// <summary>
/// Popup structurée de création/édition d'une connexion ou d'un dossier :
/// champs essentiels dans l'ordre (protocole, nom, hôte, port, utilisateur avec
/// coffre, mot de passe masqué), options principales, héritage global.
/// </summary>
public partial class EditWindow : Window
{
    private readonly ConnectionFormViewModel _vm;
    private readonly MainViewModel? _main;

    // Ctor par défaut exigé par le runtime loader XAML (jamais utilisé en pratique).
    public EditWindow() : this(new ConnectionInfo(), null) { }

    public EditWindow(ConnectionInfo target, MainViewModel? main = null)
    {
        InitializeComponent();
        _main = main;
        _vm = new ConnectionFormViewModel(target, main);
        DataContext = _vm;

        Title = _vm.IsContainer ? "Éditer le dossier" : "Éditer la connexion";
        UpdateHeader();
        _vm.Changed += OnFormChanged;
    }

    private void UpdateHeader()
    {
        HeaderText.Text = _vm.IsContainer ? $"📁 {_vm.Target.Name}" : $"🖥️ {_vm.Target.Name}";
        SubHeaderText.Text = _vm.IsContainer
            ? "Dossier de connexions"
            : $"{_vm.Target.Protocol} — {_vm.Target.Hostname}:{_vm.Target.Port}";
    }

    private void OnFormChanged()
    {
        UpdateHeader();
        if (_main == null) return;
        _main.IsModified = true;
        if (ReferenceEquals(_main.SelectedNode?.Source, _vm.Target))
            _main.SelectedNode?.RaiseChanged();
    }

    // ----- Coffre -----

    private void OnVaultButtonClick(object? sender, RoutedEventArgs e)
    {
        // Le contenu d'un Flyout n'hérite pas du DataContext : on le branche à l'ouverture,
        // et l'état du bouton se calcule en code (pas de binding à l'ouverture du popup).
        VaultFlyoutPanel.DataContext = _vm;
        _vm.RefreshVault();
        VaultFlyoutStatus.Text = _vm.VaultStatus;
        UnlockVaultButton.IsVisible = !_vm.IsVaultUnlocked;
    }

    private async void OnVaultPick(object? sender, SelectionChangedEventArgs e)
    {
        if (VaultListBox.SelectedItem is not string name) return;
        VaultListBox.SelectedItem = null;
        CoffreButton.Flyout?.Hide();
        await _vm.PickCredentialCommand.ExecuteAsync(name);
    }

    private async void OnUnlockVaultClick(object? sender, RoutedEventArgs e)
        => await _vm.UnlockVaultCommand.ExecuteAsync(null);

    private async void OnSaveToVaultClick(object? sender, RoutedEventArgs e)
        => await _vm.SaveToVaultCommand.ExecuteAsync(null);

    private void OnClearCredentialClick(object? sender, RoutedEventArgs e)
        => _vm.ClearCredentialCommand.Execute(null);

    // ----- Bitwarden / Vaultwarden (CLI bw) -----

    private void OnBitwardenClick(object? sender, RoutedEventArgs e)
    {
        if (_main == null) return;

        // Sélecteur branché sur le service partagé (le jeton de déverrouillage est
        // réutilisé entre l'éditeur et l'ouverture de session). Construit en code
        // car le service est injecté au constructeur du contrôle.
        Views.BitwardenPickerView picker = new(_main.Bitwarden)
        {
            Width = 360,
            Margin = new Avalonia.Thickness(4)
        };
        picker.CredentialPicked += OnBitwardenPicked;

        // Copie vers le coffre intégré : proposée, jamais obligatoire.
        CheckBox copyToVault = new()
        {
            Content = "Copier aussi vers le coffre intégré Moskito",
            Margin = new Avalonia.Thickness(4, 0, 4, 4)
        };
        _copyToVault = copyToVault;

        StackPanel panel = new();
        panel.Children.Add(picker);
        panel.Children.Add(copyToVault);

        Flyout flyout = new()
        {
            Placement = PlacementMode.BottomEdgeAlignedRight,
            Content = panel
        };
        BitwardenButton.Flyout = flyout;
        flyout.ShowAt(BitwardenButton);
    }

    private CheckBox? _copyToVault;

    private void OnBitwardenPicked(object? sender, Services.Bitwarden.BitwardenCredential credential)
    {
        _vm.ApplyExternalCredential(credential.Username, credential.Password,
            credential.Domain, credential.ItemRef);

        // Option : copier l'identifiant vers le coffre intégré (jamais automatique).
        if (_copyToVault?.IsChecked == true && _main != null)
        {
            try
            {
                _main.Vault.ImportFrom(credential, overwrite: true);
                _vm.VaultStatus = $"Identifiant « {credential.Name} » copié vers le coffre intégré.";
            }
            catch (Exception ex)
            {
                _vm.VaultStatus = $"Copie vers le coffre intégré impossible : {ex.Message}";
            }
        }

        BitwardenButton.Flyout?.Hide();
    }

    // ----- Actions -----

    private void OnAllPropertiesClick(object? sender, RoutedEventArgs e)
    {
        if (_main == null) return;
        var window = new SettingsWindow(_main, SettingsWindow.Section.Properties);
        window.Show(this);
    }

    private void OnClose(object? sender, RoutedEventArgs e) => Close();
}
