using Avalonia.Controls;
using Avalonia.Input;

namespace Moskito.Sessions;

/// <summary>
/// Session SSH : terminal interactif plein cadre + fine barre d'état.
/// Les frappes partent directement vers le shell distant (flux brut).
/// </summary>
public partial class SshSessionView : UserControl
{
    public SshSessionView()
    {
        InitializeComponent();

        TerminalControl.Input += data =>
        {
            if (DataContext is SshSessionViewModel vm) _ = vm.SendRawAsync(data);
        };

        // Le terminal prend le focus dès l'ouverture : on tape immédiatement.
        AttachedToVisualTree += (_, _) => TerminalControl.Focus(NavigationMethod.Unspecified);
    }
}
