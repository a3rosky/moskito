using Avalonia.Controls;
using Avalonia.Interactivity;
using Moskito.ViewModels;

namespace Moskito.Views;

/// <summary>
/// Guide de premier démarrage (assistant en 5 étapes) : création du coffre,
/// identifiants, première connexion, rappels. Proposé au premier lancement,
/// rejouable via Aide → Guide de démarrage.
/// </summary>
public partial class TourWindow : Window
{
    private readonly MainViewModel _vm;
    private int _step;

    // Ctor par défaut exigé par le loader XAML (jamais utilisé en pratique).
    public TourWindow() : this(new MainViewModel()) { }

    public TourWindow(MainViewModel vm)
    {
        InitializeComponent();
        _vm = vm;
        DataContext = vm;
        ShowStep(0);
    }

    private Control[] Pages => [Page1, Page2, Page3, Page4, Page5];
    private Button[] StepButtons => [Step1, Step2, Step3, Step4, Step5];

    private void ShowStep(int step)
    {
        _step = Math.Clamp(step, 0, 4);
        for (int i = 0; i < Pages.Length; i++)
        {
            Pages[i].IsVisible = i == _step;
            bool selected = i == _step;
            if (selected && !StepButtons[i].Classes.Contains("stepselected"))
                StepButtons[i].Classes.Add("stepselected");
            else if (!selected && StepButtons[i].Classes.Contains("stepselected"))
                StepButtons[i].Classes.Remove("stepselected");
        }

        PrevButton.IsEnabled = _step > 0;
        NextButton.Content = _step == Pages.Length - 1 ? "Terminer" : "Suivant";

        // Statut du coffre (étape 2) : créé ou non, mode courant.
        if (_step == 1)
        {
            VaultStatusText.Text = System.IO.File.Exists(Security.VaultService.VaultPath)
                ? "Un coffre existe déjà sur cet ordinateur." : "Aucun coffre pour l'instant.";
            bool thirdParty = AppOptions.Current.VaultMode == VaultMode.ThirdParty;
            VaultThirdPartyRadio.IsChecked = thirdParty;
            VaultIntegratedRadio.IsChecked = !thirdParty;
        }
    }

    private void OnStep(object? sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string tag } && int.TryParse(tag, out int step))
            ShowStep(step);
    }

    private void OnPrev(object? sender, RoutedEventArgs e) => ShowStep(_step - 1);

    private void OnNext(object? sender, RoutedEventArgs e)
    {
        if (_step == Pages.Length - 1)
        {
            Finish();
            return;
        }
        ShowStep(_step + 1);
    }

    private void Finish()
    {
        if (SkipCheck.IsChecked == true) TourState.MarkDone();
        Close();
    }

    protected override void OnClosing(WindowClosingEventArgs e)
    {
        base.OnClosing(e);
        // Case cochée mais bouton « Terminer » non utilisé (fermeture par ✕) :
        // respecter le choix de l'utilisateur.
        if (SkipCheck.IsChecked == true) TourState.MarkDone();
    }

    // ----- Actions des étapes -----

    private async void OnCreateVault(object? sender, RoutedEventArgs e)
    {
        // Le choix de source est mémorisé dès cette étape (modifiable ensuite).
        AppOptions.Current.VaultMode = VaultThirdPartyRadio.IsChecked == true
            ? VaultMode.ThirdParty
            : VaultMode.Integrated;

        var window = new VaultWindow(_vm);
        await window.ShowDialog(this);
        ShowStep(_step); // rafraîchit le statut
    }

    private async void OnManageVault(object? sender, RoutedEventArgs e)
    {
        var window = new VaultWindow(_vm);
        await window.ShowDialog(this);
    }

    private void OnCreateConnection(object? sender, RoutedEventArgs e)
        => _vm.AddConnectionCommand.Execute(null);
}
