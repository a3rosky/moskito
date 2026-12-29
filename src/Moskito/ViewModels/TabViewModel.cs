using CommunityToolkit.Mvvm.ComponentModel;
using mRemoteNG.Connection;
using Moskito.Sessions;

namespace Moskito.ViewModels;

/// <summary>
/// Onglet de session : contient le backend de protocole choisi par <see cref="SessionFactory"/>
/// (terminal SSH embarqué, FreeRDP intégré à la fenêtre, navigateur…).
/// </summary>
public partial class TabViewModel : ViewModelBase, IDisposable
{
    /// <param name="sessionTarget">Cible de session (clone resolu depuis le coffre si utilise).</param>
    /// <param name="password">Mot de passe saisi a l'ouverture (jamais ecrit au disque).</param>
    /// <param name="sourceConnection">Connexion d'origine du modele (deduplication + titre).</param>
    public TabViewModel(ConnectionInfo sessionTarget, string? password = null, ConnectionInfo? sourceConnection = null)
    {
        SessionTarget = sessionTarget;
        Connection = sourceConnection ?? sessionTarget;
        EffectivePassword = string.IsNullOrEmpty(password) ? sessionTarget.Password : password;
        Session = SessionFactory.Create(sessionTarget, EffectivePassword);

        // Session externe terminée après connexion (ex. déconnexion RDP) : demande
        // la fermeture de l'onglet au viewmodel principal.
        if (Session is Sessions.ExternalSessionViewModel external)
            external.CloseRequested += () => CloseRequested?.Invoke();
    }

    /// <summary>Levé quand la session demande la fermeture de son onglet.</summary>
    public event Action? CloseRequested;

    /// <summary>Horodatage d'ouverture de la session (panneau « Session » : durée).</summary>
    public DateTime CreatedUtc { get; } = DateTime.UtcNow;

    /// <summary>Objet reel utilise par le backend de protocole (clone resolu).</summary>
    public ConnectionInfo SessionTarget { get; }

    public ConnectionInfo Connection { get; }

    /// <summary>Mot de passe utilisé pour cette session (fichier ou demande à l'ouverture).</summary>
    public string? EffectivePassword { get; }

    /// <summary>Backend de session (view model du contenu de l'onglet).</summary>
    public ViewModelBase Session { get; }

    public string Title => string.IsNullOrEmpty(Connection.Name) ? Connection.Hostname : Connection.Name;

    /// <summary>Icône 16 px de l'onglet (PNG embarqué), comme la barre d'onglets de mRemoteNG.</summary>
    public Avalonia.Media.Imaging.Bitmap? IconImage => Icons.ForConnection(Connection, 16);

    public void Dispose()
    {
        (Session as IDisposable)?.Dispose();
    }
}
