using mRemoteNG.Connection;
using Moskito.ViewModels;

namespace Moskito.Sessions;

/// <summary>
/// Session RDP intégrée dans l'onglet : FreeRDP tourne dans une fenêtre X11 enfant
/// de la fenêtre Moskito (/parent-window), pilotée par <see cref="RdpSessionView"/>.
/// </summary>
public sealed class RdpSessionViewModel : ExternalSessionViewModel
{
    public RdpSessionViewModel(ConnectionInfo connection, string password)
        : base(connection, "FreeRDP", SessionFactory.FindRdpViewer(),
            SessionFactory.BuildRdpArgs(connection, password), requireParentWindow: true)
    {
    }

    /// <summary>Déconnexion RDP → l'onglet se ferme tout seul (jamais d'écran de journal).</summary>
    protected override bool AutoCloseOnSessionEnd => true;
}
