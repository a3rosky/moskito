using Avalonia.Controls;
using Avalonia.Input;

namespace Moskito.Sessions;

/// <summary>
/// Session Telnet/Rlogin/RAW : terminal interactif plein cadre + fine barre
/// d'état. La saisie part octet par octet sur la socket.
/// </summary>
public partial class TelnetSessionView : UserControl
{
    public TelnetSessionView()
    {
        InitializeComponent();

        TerminalControl.Input += data =>
        {
            if (DataContext is TelnetSessionViewModel vm) _ = vm.SendRawAsync(data);
        };

        // Le terminal prend le focus dès l'ouverture : on tape immédiatement.
        AttachedToVisualTree += (_, _) => TerminalControl.Focus(NavigationMethod.Unspecified);
    }
}
