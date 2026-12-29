using System.Collections.ObjectModel;
using System.Diagnostics;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using mRemoteNG.Connection;
using Moskito.ViewModels;

namespace Moskito.Sessions;

/// <summary>
/// Session déléguée à un visualiseur externe (FreeRDP pour RDP, TigerVNC pour VNC).
/// Modes :
///  - intégré (RequireParentWindow) : FreeRDP tourne dans une fenêtre X11 enfant
///    créée DANS l'onglet Moskito (/parent-window) — l'UI pilote le viewport ;
///  - externe (défaut) : le visualiseur ouvre sa propre fenêtre.
/// </summary>
public partial class ExternalSessionViewModel : ViewModelBase, ISessionMetrics, IDisposable
{
    private Process? _process;
    private readonly string[] _arguments;
    private readonly bool _requireParentWindow;
    private readonly bool _autoCloseOnSessionEnd;
    private readonly Action? _onDisposed;
    private X11ChildWindow? _nativeWindow;
    private bool _started;
    private DateTime _startedUtc;
    private bool _sessionEstablished;
    private (int X, int Y, int Width, int Height)? _lastViewport;

    public ExternalSessionViewModel(ConnectionInfo connection, string viewerName, string executable,
        string[] arguments, bool requireParentWindow = false, bool autoCloseOnSessionEnd = false,
        Action? onDisposed = null)
    {
        Connection = connection;
        ViewerName = viewerName;
        Executable = executable;
        _arguments = arguments;
        _requireParentWindow = requireParentWindow;
        _autoCloseOnSessionEnd = autoCloseOnSessionEnd;
        _onDisposed = onDisposed;

        Log.Add($"Connexion {connection.Name} → {connection.Hostname}:{connection.Port} ({connection.Protocol})");
        Status = requireParentWindow ? "Préparation de l'intégration…" : "Démarrage…";

        // En mode intégré, le démarrage attend AttachHostWindow (XID fourni par la vue).
        if (!requireParentWindow) StartProcess(IntPtr.Zero);
    }

    public ConnectionInfo Connection { get; }

    public string ViewerName { get; }

    public string Executable { get; }

    public ObservableCollection<string> Log { get; } = [];

    [ObservableProperty]
    public partial string Status { get; set; } = "Démarrage…";

    [ObservableProperty]
    public partial bool IsRunning { get; set; } = true;

    /// <summary>La session attend une fenêtre parente native (intégration dans l'onglet).</summary>
    public bool RequireParentWindow => _requireParentWindow;

    // ----- Métriques (panneau « Session ») -----

    /// <summary>Taille du rendu intégré (viewport FreeRDP/VNC), si connue.</summary>
    public (int Width, int Height)? ViewportSize =>
        _lastViewport is { } vp ? (vp.Width, vp.Height) : null;

    /// <summary>Octets lus par le processus hôte (approximation E/S, Linux).</summary>
    public long BytesIn => ReadProcessIo().In;

    /// <summary>Octets écrits par le processus hôte (approximation E/S, Linux).</summary>
    public long BytesOut => ReadProcessIo().Out;

    /// <summary>
    /// rchar/wchar de /proc comptent les read()/write() du processus, flux réseau
    /// compris — approximation honnête du débit d'une session externe. 0 ailleurs.
    /// </summary>
    private (long In, long Out) ReadProcessIo()
    {
        try
        {
            if (_process is not { HasExited: false } p) return (0, 0);
            long r = 0, w = 0;
            foreach (string line in File.ReadAllLines($"/proc/{p.Id}/io"))
            {
                if (line.StartsWith("rchar:")) r = long.Parse(line[6..].Trim());
                else if (line.StartsWith("wchar:")) w = long.Parse(line[6..].Trim());
            }
            return (r, w);
        }
        catch
        {
            return (0, 0); // non Linux ou processus terminé
        }
    }

    /// <summary>
    /// Vrai : l'onglet se ferme tout seul quand la session se termine après connexion
    /// (déconnexion propre — l'écran de journal ne doit pas rester affiché).
    /// </summary>
    protected virtual bool AutoCloseOnSessionEnd => _autoCloseOnSessionEnd;

    /// <summary>Levé quand la session est finie et que l'onglet doit se fermer.</summary>
    public event Action? CloseRequested;

    // ----- Pilotage de la fenêtre native (appelé par la vue) -----

    /// <summary>
    /// Fournit la fenêtre X11 de l'application et le viewport (coordonnées locales
    /// dans cette fenêtre). Démarre le processus au premier appel.
    /// </summary>
    public void AttachHostWindow(IntPtr parentXid, int x, int y, int width, int height)
    {
        _lastViewport = (x, y, width, height);
        if (!_requireParentWindow || !_started)
        {
            if (_nativeWindow == null)
            {
                _nativeWindow = new X11ChildWindow();
                if (!_nativeWindow.Create(parentXid, x, y, width, height))
                {
                    _nativeWindow.Dispose();
                    _nativeWindow = null;
                }
            }
            else
            {
                _nativeWindow.MoveResize(x, y, width, height);
                _nativeWindow.Show();
            }

            if (!_started) StartProcess(_nativeWindow?.Handle ?? IntPtr.Zero);
        }
        else
        {
            _nativeWindow?.MoveResize(x, y, width, height);
            _nativeWindow?.Show();
        }
    }

    /// <summary>Masque la fenêtre native (onglet devenu inactif, session toujours vivante).</summary>
    public void HideViewport() => _nativeWindow?.Hide();

    /// <summary>
    /// Ré-applique le viewport après le démarrage de l'application hôte : sa fenêtre
    /// n'existe qu'après connexion, et c'est son ConfigureNotify qui déclenche le
    /// dynamic display update vers le serveur RDP (redimensionnement du bureau distant).
    /// </summary>
    private void ScheduleViewportRefits()
    {
        if (!_requireParentWindow) return;
        _ = Task.Run(async () =>
        {
            foreach (int delay in new[] { 800, 2000, 5000 })
            {
                await Task.Delay(delay);
                if (!_started) return;
                Avalonia.Threading.Dispatcher.UIThread.Post(ApplyViewport);
            }
        });
    }

    private void ApplyViewport()
    {
        if (_nativeWindow == null || _lastViewport is not { } vp) return;
        _nativeWindow.MoveResize(vp.X, vp.Y, vp.Width, vp.Height);
    }

    // ----- Processus -----

    private void StartProcess(IntPtr parentWindow)
    {
        if (_started) return;
        _started = true;

        List<string> args = [.. _arguments];
        if (parentWindow != IntPtr.Zero)
            args.Add($"/parent-window:0x{parentWindow.ToInt64():x}");

        Log.Add($"Lancement : {Executable} {string.Join(' ', MaskPassword(args))}");

        try
        {
            ProcessStartInfo psi = new(Executable)
            {
                UseShellExecute = false,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
                CreateNoWindow = true
            };
            foreach (string argument in args) psi.ArgumentList.Add(argument);

            _process = new Process { StartInfo = psi, EnableRaisingEvents = true };
            _process.OutputDataReceived += (_, e) => AppendIfNotNull(e.Data);
            _process.ErrorDataReceived += (_, e) => AppendIfNotNull(e.Data);
            _process.Exited += (_, _) =>
            {
                int code = _process.ExitCode;

                // Session établie puis terminée (déconnexion, fin de bureau distant) :
                // l'onglet se ferme tout seul au lieu d'afficher le journal FreeRDP.
                bool established = _sessionEstablished ||
                                   DateTime.UtcNow - _startedUtc > TimeSpan.FromSeconds(10);
                if (AutoCloseOnSessionEnd && established)
                {
                    Avalonia.Threading.Dispatcher.UIThread.Post(() =>
                    {
                        IsRunning = false;
                        Status = code == 0 ? "Session terminée." : $"Session terminée (code {code})";
                        CloseRequested?.Invoke();
                    });
                    return;
                }

                AppendIfNotNull($"[Processus terminé, code {code}]");
                if (code != 0)
                {
                    AppendIfNotNull("[Échec de la connexion. Causes possibles : hôte/port inaccessible,");
                    AppendIfNotNull(" identifiants refusés, ou pare-feu bloquant le port.]");
                }
                Avalonia.Threading.Dispatcher.UIThread.Post(() =>
                {
                    IsRunning = false;
                    if (code != 0) Status = $"Session terminée avec une erreur (code {code})";
                    else Status = "Session terminée.";
                });
            };

            if (!_process.Start())
                throw new InvalidOperationException("Le processus n'a pas démarré.");

            _startedUtc = DateTime.UtcNow;
            _process.BeginOutputReadLine();
            _process.BeginErrorReadLine();
            Status = $"Session ouverte dans {ViewerName}";

            // FreeRDP crée sa fenêtre APRÈS le premier positionnement : on re-applique
            // le viewport (et la taille des enfants) une fois sa fenêtre apparue.
            ScheduleViewportRefits();
        }
        catch (Exception ex)
        {
            Status = $"Échec du lancement de {Executable} : {ex.Message}";
            Log.Add(ex.Message);
            Log.Add("Vérifiez que le paquet est installé (freerdp3-x11 / tigervnc-viewer).");
            IsRunning = false;
        }
    }

    /// <summary>Masque les arguments de type /p:… dans le journal.</summary>
    private static IEnumerable<string> MaskPassword(IEnumerable<string> arguments)
    {
        foreach (string argument in arguments)
        {
            if (argument.StartsWith("/p:", StringComparison.Ordinal))
                yield return "/p:********";
            else
                yield return argument;
        }
    }

    private void AppendIfNotNull(string? line)
    {
        if (line == null) return;

        // Détection « session établie » (FreeRDP) : logon accepté, info de session
        // ou déconnexion explicite de l'utilisateur — auquel cas la fermeture de
        // l'onglet est automatique plutôt qu'un écran d'erreur.
        if (line.Contains("Logon Info", StringComparison.OrdinalIgnoreCase) ||
            line.Contains("session_info", StringComparison.OrdinalIgnoreCase) ||
            line.Contains("ERRINFO_LOGOFF", StringComparison.OrdinalIgnoreCase) ||
            line.Contains("connected", StringComparison.OrdinalIgnoreCase))
        {
            _sessionEstablished = true;
        }

        Avalonia.Threading.Dispatcher.UIThread.Post(() => Log.Add(line));
    }

    [RelayCommand]
    private void Stop()
    {
        try
        {
            if (_process is { HasExited: false }) _process.Kill(entireProcessTree: true);
        }
        catch (Exception ex)
        {
            Log.Add($"Arrêt impossible : {ex.Message}");
        }
    }

    public void Dispose()
    {
        try
        {
            if (_process is { HasExited: false }) _process.Kill(entireProcessTree: true);
            _process?.Dispose();
        }
        catch
        {
            // Déjà terminé.
        }

        _nativeWindow?.Dispose();
        _nativeWindow = null;

        // Nettoyage de session (identifiants mstsc, fichiers temporaires…).
        try { _onDisposed?.Invoke(); } catch { }
    }
}
