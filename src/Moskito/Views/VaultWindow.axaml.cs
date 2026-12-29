using Avalonia.Controls;
using Avalonia.Interactivity;
using Moskito.Security;
using Moskito.ViewModels;

namespace Moskito.Views;

/// <summary>Gestion du coffre : liste + formulaire, verrouillage/déverrouillage.</summary>
public partial class VaultWindow : Window
{
    private readonly MainViewModel _vm;

    /// <summary>Usage réel : la fenêtre reçoit le ViewModel de la fenêtre principale.</summary>
    public VaultWindow(MainViewModel viewModel)
    {
        InitializeComponent();
        _vm = viewModel;
        RefreshState();
    }

    /// <summary>Constructeur minimal exigé par le chargeur XAML (aperçu/design).</summary>
    public VaultWindow()
        : this(new MainViewModel())
    {
    }

    private VaultService Vault => _vm.Vault;

    private void RefreshState()
    {
        if (Vault.IsUnlocked)
        {
            StatusText.Text = Vault.Exists
                ? $"Coffre déverrouillé — {Vault.Items.Count} identifiant(s) — {VaultService.VaultPath}"
                : "Coffre vide (non encore créé) — choisissez « Créer » après saisie du mot de passe maître";
            LockButton.Content = "Verrouiller";
            RefreshList();
        }
        else
        {
            StatusText.Text = Vault.Exists
                ? "Coffre verrouillé — saisissez le mot de passe maître pour le déverrouiller."
                : "Aucun coffre — vous allez en créer un avec un mot de passe maître.";
            LockButton.Content = "Déverrouiller…";
            ItemsList.ItemsSource = null;
            SetFormEnabled(false);
        }
    }

    private void SetFormEnabled(bool enabled)
    {
        NameInput.IsEnabled = enabled;
        UsernameInput.IsEnabled = enabled;
        DomainInput.IsEnabled = enabled;
        PasswordInput.IsEnabled = enabled;
        DescriptionInput.IsEnabled = enabled;
    }

    private void RefreshList(string? selectName = null)
    {
        if (!Vault.IsUnlocked) return;
        ItemsList.ItemsSource = Vault.Names().ToList();
        SetFormEnabled(true);
        if (selectName != null)
            ItemsList.SelectedItem = selectName;
    }

    private void OnSelectionChanged(object? sender, SelectionChangedEventArgs e)
    {
        if (ItemsList.SelectedItem is not string name || !Vault.IsUnlocked) return;
        VaultItem? item = Vault.Get(name);
        if (item == null) return;
        NameInput.Text = item.Name;
        UsernameInput.Text = item.Username;
        DomainInput.Text = item.Domain;
        PasswordInput.Text = item.Password;
        DescriptionInput.Text = item.Description;
    }

    private async void OnLockClick(object? sender, RoutedEventArgs e)
    {
        try
        {
            if (Vault.IsUnlocked)
            {
                Vault.Lock();
                RefreshState();
                return;
            }

            // Premier usage : création, sinon déverrouillage.
            bool creating = !Vault.Exists;
            var prompt = new PasswordPromptWindow
            {
                Target = creating ? "Création du coffre Moskito" : "Déverrouillage du coffre Moskito",
                Message = creating
                    ? "Définissez un mot de passe maître. Il sera demandé à chaque ouverture du coffre — conservez-le précieusement : sans lui, les identifiants sont irrécupérables."
                    : "Saisissez le mot de passe maître du coffre."
            };
            string? master = await prompt.ShowDialog<string?>(this);
            if (master == null) return;

            if (creating) Vault.Create(master);
            else Vault.Unlock(master);

            RefreshState();
            StatusText.Text = creating
                ? "Coffre créé et déverrouillé."
                : "Coffre déverrouillé.";
        }
        catch (VaultException ex)
        {
            StatusText.Text = ex.Message;
        }
    }

    private void OnNewClick(object? sender, RoutedEventArgs e)
    {
        if (!Vault.IsUnlocked) { StatusText.Text = "Déverrouillez d'abord le coffre."; return; }
        ItemsList.SelectedItem = null;
        NameInput.Text = string.Empty;
        UsernameInput.Text = string.Empty;
        DomainInput.Text = string.Empty;
        PasswordInput.Text = string.Empty;
        DescriptionInput.Text = string.Empty;
        NameInput.Focus();
    }

    private void OnSaveClick(object? sender, RoutedEventArgs e)
    {
        if (!Vault.IsUnlocked) { StatusText.Text = "Déverrouillez d'abord le coffre."; return; }
        try
        {
            Vault.Put(new VaultItem
            {
                Name = NameInput.Text?.Trim() ?? string.Empty,
                Username = UsernameInput.Text ?? string.Empty,
                Domain = DomainInput.Text ?? string.Empty,
                Password = PasswordInput.Text ?? string.Empty,
                Description = DescriptionInput.Text ?? string.Empty
            });
            RefreshList(NameInput.Text?.Trim());
            StatusText.Text = $"Identifiant « {NameInput.Text} » enregistré dans le coffre.";
        }
        catch (VaultException ex)
        {
            StatusText.Text = ex.Message;
        }
    }

    private async void OnDeleteClick(object? sender, RoutedEventArgs e)
    {
        if (!Vault.IsUnlocked) return;
        string name = NameInput.Text?.Trim() ?? string.Empty;
        if (string.IsNullOrEmpty(name)) return;

        var confirm = new ConfirmWindow("Supprimer l'identifiant",
            $"Supprimer l'identifiant « {name} » du coffre ?\nLes connexions qui l'utilisent devront en choisir un autre.");
        if (!await confirm.ShowDialog<bool>(this)) return;

        Vault.Remove(name);
        RefreshList();
        StatusText.Text = $"Identifiant « {name} » supprimé.";
    }

    private void OnCloseClick(object? sender, RoutedEventArgs e) => Close();
}
