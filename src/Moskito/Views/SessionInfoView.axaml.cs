using Avalonia.Controls;
using Avalonia.Threading;
using Moskito.ViewModels;

namespace Moskito.Views;

/// <summary>
/// Panneau « Session » : informations dynamiques de la session en cours.
/// Un timer de 1 s anime durée/statut/métriques ; la latence est sondée par le
/// viewmodel (toutes les 10 s, jamais bloquante).
/// </summary>
public partial class SessionInfoView : UserControl
{
    private DispatcherTimer? _timer;

    public SessionInfoView()
    {
        InitializeComponent();

        DataContextChanged += (_, _) => AttachTimer();
        AttachedToVisualTree += (_, _) => AttachTimer();
        DetachedFromVisualTree += (_, _) => _timer?.Stop();
    }

    private void AttachTimer()
    {
        if (DataContext is not SessionInfoViewModel vm) return;

        _timer ??= new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _timer.Tick -= OnTick;
        _timer.Tick += OnTick;
        _timer.Start();

        // Le panneau suit l'onglet sélectionné : le viewmodel principal appelle
        // Attach() à chaque changement ; on anime juste la valeur ici.
        vm.UpdateTick();
    }

    private void OnTick(object? sender, EventArgs e)
        => (DataContext as SessionInfoViewModel)?.UpdateTick();
}
