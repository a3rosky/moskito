using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Moskito.Services.Bitwarden;

namespace Moskito.Views;

/// <summary>
/// Contrôle réutilisable de sélection d'un identifiant depuis le coffre
/// Bitwarden/Vaultwarden (CLI officielle <c>bw</c>) : statut du coffre,
/// déverrouillage par mot de passe maître (masqué), recherche, liste des items
/// (nom, utilisateur, URI) et rafraîchissement.
/// Quand un item est choisi (double-clic ou bouton), l'événement
/// <see cref="CredentialPicked"/> porte l'identifiant résolu (utilisateur, mot de
/// passe, domaine) et la référence <c>bw:&lt;id&gt;</c> à stocker dans
/// l'attribut <c>MoskitoCredential</c> de la connexion.
/// </summary>
public partial class BitwardenPickerView : UserControl
{
    private readonly BitwardenVaultService _service;
    private CancellationTokenSource? _searchCts;
    private bool _started;

    /// <summary>Service <c>bw</c> utilisé par ce contrôle (injectable pour les tests).</summary>
    public BitwardenVaultService Service => _service;

    /// <summary>Élevé quand l'utilisateur choisit un item du coffre.</summary>
    public event EventHandler<BitwardenCredential>? CredentialPicked;

    /// <summary>Constructeur réel : le service peut être partagé avec l'appelant.</summary>
    public BitwardenPickerView(BitwardenVaultService service)
    {
        InitializeComponent();
        _service = service;
        AttachedToVisualTree += OnAttached;
    }

    /// <summary>Constructeur minimal (aperçu/design et création XAML).</summary>
    public BitwardenPickerView()
        : this(new BitwardenVaultService())
    {
    }

    private async void OnAttached(object? sender, Avalonia.VisualTreeAttachmentEventArgs e)
    {
        if (_started) return;
        _started = true;
        await RefreshAsync();
    }

    /// <summary>
    /// Interroge l'état du coffre puis rafraîchit la liste des items.
    /// Peut être appelé à tout moment par l'hôte.
    /// </summary>
    public async Task RefreshAsync()
    {
        SetBusy(true);
        try
        {
            BitwardenVaultState state = await _service.GetStatusAsync();
            if (state == BitwardenVaultState.Unlocked)
            {
                await SearchAsync(CancellationToken.None);
            }
            else
            {
                ItemsList.ItemsSource = null;
                SelectButton.IsEnabled = false;
                UpdateStatus(state);
            }
        }
        catch (BitwardenVaultException ex)
        {
            StatusText.Text = ex.Message;
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async void OnRefreshClick(object? sender, RoutedEventArgs e)
    {
        SetBusy(true);
        try
        {
            // Rafraîchit d'abord la copie locale depuis le coffre distant ;
            // hors-ligne, on conserve la copie locale sans encombrer l'affichage.
            try { await _service.SyncAsync(); }
            catch (BitwardenVaultException) { /* verrouillé ou hors-ligne */ }
        }
        finally
        {
            SetBusy(false);
        }
        await RefreshAsync();
    }

    private async void OnUnlockClick(object? sender, RoutedEventArgs e) => await UnlockAsync();

    private async void OnMasterPasswordKeyDown(object? sender, KeyEventArgs e)
    {
        if (e.Key != Key.Enter) return;
        e.Handled = true;
        await UnlockAsync();
    }

    private async Task UnlockAsync()
    {
        string master = MasterPasswordInput.Text ?? string.Empty;
        if (master.Length == 0)
        {
            StatusText.Text = "Saisissez le mot de passe maître du coffre.";
            return;
        }

        SetBusy(true);
        try
        {
            await _service.UnlockAsync(master);
            MasterPasswordInput.Text = string.Empty;   // le secret ne reste jamais dans le champ
            await SearchAsync(CancellationToken.None);
        }
        catch (BitwardenVaultException ex)
        {
            StatusText.Text = ex.Message;
        }
        finally
        {
            SetBusy(false);
        }
    }

    private async void OnSearchTextChanged(object? sender, TextChangedEventArgs e)
    {
        _searchCts?.Cancel();
        CancellationTokenSource cts = new();
        _searchCts = cts;
        try
        {
            // Léger antirebond : la CLI bw met ~200 ms à démarrer par invocation.
            await Task.Delay(250, cts.Token);
            await SearchAsync(cts.Token);
        }
        catch (OperationCanceledException)
        {
            // nouvelle frappe : la recherche précédente est abandonnée
        }
    }

    private async Task SearchAsync(CancellationToken ct)
    {
        if (_service.State != BitwardenVaultState.Unlocked) return;

        try
        {
            IReadOnlyList<BitwardenListItem> items = await _service.ListItemsAsync(SearchInput.Text, ct);
            if (ct.IsCancellationRequested) return;

            ItemsList.ItemsSource = items;
            SelectButton.IsEnabled = false;
            StatusText.Text = $"Coffre déverrouillé — {items.Count} élément(s) affiché(s).";
        }
        catch (OperationCanceledException)
        {
            // abandonnée : une recherche plus récente prend le relais
        }
        catch (BitwardenVaultException ex)
        {
            if (ct.IsCancellationRequested) return;
            ItemsList.ItemsSource = null;
            StatusText.Text = ex.Message;
        }
    }

    private void OnSelectionChanged(object? sender, SelectionChangedEventArgs e) =>
        SelectButton.IsEnabled = ItemsList.SelectedItem is BitwardenListItem;

    private async void OnSelectClick(object? sender, RoutedEventArgs e) => await PickSelectedAsync();

    private async void OnItemDoubleTapped(object? sender, RoutedEventArgs e) => await PickSelectedAsync();

    private async Task PickSelectedAsync()
    {
        if (ItemsList.SelectedItem is not BitwardenListItem item) return;

        SetBusy(true);
        try
        {
            BitwardenItemDetail detail = await _service.GetItemAsync(item.Id);
            BitwardenCredential credential = new(
                detail.Username,
                detail.Password,
                detail.Domain,
                BitwardenReference.Format(detail.Id));

            CredentialPicked?.Invoke(this, credential);
            StatusText.Text = $"Identifiant « {item.Name} » sélectionné.";
        }
        catch (BitwardenVaultException ex)
        {
            StatusText.Text = ex.Message;
        }
        finally
        {
            SetBusy(false);
        }
    }

    /// <summary>Affiche l'état du coffre dans la barre de statut et pilote la zone de déverrouillage.</summary>
    private void UpdateStatus(BitwardenVaultState state)
    {
        UnlockPanel.IsVisible = state == BitwardenVaultState.Locked;
        StatusText.Text = state switch
        {
            BitwardenVaultState.NotInstalled =>
                $"CLI bw introuvable — {BitwardenVaultService.InstallHint}",
            BitwardenVaultState.NotLoggedIn =>
                "Non connecté à Bitwarden/Vaultwarden — ouvrez une session avec « bw login » dans un terminal, puis rafraîchissez.",
            BitwardenVaultState.Locked =>
                "Coffre verrouillé — saisissez le mot de passe maître pour le déverrouiller.",
            _ => "Coffre déverrouillé."
        };
    }

    /// <summary>Verrouille les contrôles pendant une opération (aucun blocage de l'UI, simple garde-fou).</summary>
    private void SetBusy(bool busy)
    {
        RefreshButton.IsEnabled = !busy;
        UnlockButton.IsEnabled = !busy;
        SelectButton.IsEnabled = !busy && ItemsList.SelectedItem is BitwardenListItem;
        SearchInput.IsEnabled = !busy;
    }
}
