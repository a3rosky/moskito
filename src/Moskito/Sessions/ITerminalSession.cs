using Moskito.Sessions.Terminal;

namespace Moskito.Sessions;

/// <summary>
/// Contrat commun des sessions terminal (SSH, Telnet) — la vue y lit le terminal
/// à afficher et y envoie les frappes clavier sans connaître le transport.
/// </summary>
public interface ITerminalSession
{
    /// <summary>Émulateur de terminal alimenté par le flux distant.</summary>
    TerminalEmulator Terminal { get; }

    /// <summary>Message d'état (barre d'état sous le terminal).</summary>
    string Status { get; }

    /// <summary>Taille courante du terminal, ex. « 120×40 ».</summary>
    string TerminalSize { get; }

    /// <summary>Vrai tant que la connexion est établie.</summary>
    bool IsConnected { get; }

    /// <summary>Envoie des octets bruts vers le serveur (frappes clavier, réponses TUI).</summary>
    Task SendRawAsync(byte[] data);
}
