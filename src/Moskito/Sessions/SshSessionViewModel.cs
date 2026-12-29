using System.Text;
using CommunityToolkit.Mvvm.ComponentModel;
using mRemoteNG.Connection;
using Moskito.Sessions.Terminal;
using Moskito.ViewModels;
using Renci.SshNet;
using Renci.SshNet.Common;
using ConnectionInfo = mRemoteNG.Connection.ConnectionInfo;

namespace Moskito.Sessions;

/// <summary>
/// Session SSH embarquée via SSH.NET : shell interactif avec PTY
/// (CreateShellStream "xterm-256color"), affiché dans le terminal intégré
/// <see cref="TerminalEmulator"/> — les applications interactives (vim, htop,
/// sudo…) fonctionnent, la saisie part octet par octet vers le flux.
/// </summary>
public partial class SshSessionViewModel : ViewModelBase, ITerminalSession, ISessionMetrics, IDisposable
{
    private readonly ConnectionInfo _connection;
    private SshClient? _client;
    private ShellStream? _shell;
    private Task? _readLoop;

    public SshSessionViewModel(ConnectionInfo connection, string? password = null)
    {
        _connection = connection;
        _password = string.IsNullOrEmpty(password) ? connection.Password : password;
        Status = "Connexion en cours…";
        Terminal.SizeChanged += OnTerminalSizeChanged;
        Terminal.Response += OnTerminalResponse;
        _ = ConnectAsync();
    }

    private readonly string? _password;

    /// <summary>Émulateur de terminal : tampon, scrollback, séquences VT.</summary>
    public TerminalEmulator Terminal { get; } = new(120, 40);

    [ObservableProperty]
    public partial string Status { get; set; }

    [ObservableProperty]
    public partial string TerminalSize { get; set; } = "120×40";

    // ----- Métriques (panneau « Session ») : comptage exact des octets échangés -----
    private long _bytesIn, _bytesOut;

    public (int Width, int Height)? ViewportSize => (Terminal.Columns, Terminal.Rows);
    public long BytesIn => Interlocked.Read(ref _bytesIn);
    public long BytesOut => Interlocked.Read(ref _bytesOut);

    [ObservableProperty]
    public partial bool IsConnected { get; set; }

    /// <summary>
    /// Construit le client SSH : mot de passe si fourni, sinon authentification par
    /// les clés de ~/.ssh (id_ed25519, id_ecdsa, id_rsa…) — utile quand le fichier
    /// de connexions ne stocke pas de mot de passe.
    /// </summary>
    private SshClient CreateClient(int port, string username)
    {
        if (!string.IsNullOrEmpty(_password))
            return new SshClient(_connection.Hostname, port, username, _password);

        List<AuthenticationMethod> methods = [];
        foreach (string keyPath in EnumeratePrivateKeyFiles())
        {
            try
            {
                methods.Add(new PrivateKeyAuthenticationMethod(username, new PrivateKeyFile(keyPath)));
                WriteMessage($"[Clé SSH proposée : {Path.GetFileName(keyPath)}]");
            }
            catch
            {
                // Clé protégée par passphrase ou format non supporté : on l'ignore.
            }
        }

        if (methods.Count == 0)
        {
            // Dernier recours : le serveur proposera peut-être autre chose (ou échouera proprement).
            methods.Add(new PasswordAuthenticationMethod(username, _password ?? string.Empty));
        }

        Renci.SshNet.ConnectionInfo connectionInfo = new(_connection.Hostname, port, username, [.. methods]);
        return new SshClient(connectionInfo);
    }

    /// <summary>Vrai si au moins une clé privée est disponible dans ~/.ssh.</summary>
    public static bool HasUsableKeys()
    {
        foreach (string _ in EnumeratePrivateKeyFiles()) return true;
        return false;
    }

    private static IEnumerable<string> EnumeratePrivateKeyFiles()
    {
        string sshDir = Path.Combine(
            Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".ssh");
        if (!Directory.Exists(sshDir)) yield break;

        // Les noms usuels d'abord, puis toute autre clé privée (sans extension .pub).
        string[] preferred = ["id_ed25519", "id_ecdsa", "id_ed25519_sk", "id_rsa", "id_dsa"];
        HashSet<string> done = new(StringComparer.Ordinal);
        foreach (string name in preferred)
        {
            string path = Path.Combine(sshDir, name);
            if (File.Exists(path))
            {
                done.Add(path);
                yield return path;
            }
        }

        foreach (string path in Directory.EnumerateFiles(sshDir, "id_*"))
        {
            if (path.EndsWith(".pub", StringComparison.Ordinal)) continue;
            if (done.Contains(path)) continue;
            yield return path;
        }
    }

    private async Task ConnectAsync()
    {
        try
        {
            string username = string.IsNullOrEmpty(_connection.Username)
                ? Environment.UserName
                : _connection.Username;

            int port = _connection.Port <= 0 ? 22 : _connection.Port;
            (int columns, int rows) = Terminal.GetSize();

            await Task.Run(() =>
            {
                _client = CreateClient(port, username);
                _client.Connect();
                // Shell interactif avec PTY : TERM=xterm-256color pour couleurs et TUI.
                _shell = _client.CreateShellStream("xterm-256color",
                    (uint)columns, (uint)rows, 800, 600, 4096);
            });

            IsConnected = true;
            Status = $"Connecté à {_connection.Hostname}:{port}";
            WriteMessage($"[Connecté à {_connection.Hostname}:{port}]");

            // Commande d'ouverture éventuelle (OpeningCommand du fichier de connexions).
            if (!string.IsNullOrWhiteSpace(_connection.OpeningCommand))
                await SendRawAsync(Encoding.UTF8.GetBytes(_connection.OpeningCommand + "\r"));

            StartReadLoop();
        }
        catch (Exception ex)
        {
            Status = $"Échec de connexion SSH : {ex.Message}";
            WriteMessage(ex.Message);
            if (ex is SshConnectionException) WriteMessage("Vérifiez l'hôte, le port et les identifiants.");
        }
    }

    private void StartReadLoop()
    {
        if (_shell == null) return;
        _readLoop = Task.Run(() =>
        {
            byte[] buffer = new byte[8192];
            try
            {
                while (_client is { IsConnected: true })
                {
                    int read = _shell.Read(buffer, 0, buffer.Length);
                    if (read <= 0) break;
                    Interlocked.Add(ref _bytesIn, read);

                    // L'émulateur vit sur le thread UI (rendu, redimensionnements).
                    byte[] chunk = buffer.AsSpan(0, read).ToArray();
                    Avalonia.Threading.Dispatcher.UIThread.Post(() => Terminal.Feed(chunk));
                }
            }
            catch (Exception ex)
            {
                WriteMessage($"[Flux interrompu : {ex.Message}]");
            }

            Avalonia.Threading.Dispatcher.UIThread.Post(() =>
            {
                Terminal.Write("\r\n[Session terminée]\r\n");
                IsConnected = false;
                Status = "Session terminée.";
            });
        });
    }

    /// <summary>Envoie des octets bruts (clavier terminal, réponses TUI).</summary>
    public async Task SendRawAsync(byte[] data)
    {
        if (_client is not { IsConnected: true } || _shell == null) return;
        try
        {
            Interlocked.Add(ref _bytesOut, data.Length);
            await Task.Run(() =>
            {
                _shell.Write(data, 0, data.Length);
                _shell.Flush();
            });
        }
        catch (Exception ex)
        {
            WriteMessage($"[Envoi impossible : {ex.Message}]");
        }
    }

    /// <summary>
    /// Le contrôle de terminal change de taille (redimensionnement d'onglet) :
    /// la nouvelle grille est annoncée au serveur (window-change).
    /// </summary>
    private void OnTerminalSizeChanged(object? sender, EventArgs e)
    {
        TerminalSize = $"{Terminal.Columns}×{Terminal.Rows}";
        if (_client is not { IsConnected: true } || _shell == null) return;

        (int columns, int rows) = Terminal.GetSize();
        _ = Task.Run(() =>
        {
            try
            {
                _shell.ChangeWindowSize((uint)columns, (uint)rows,
                    (uint)(columns * 8), (uint)(rows * 16));
            }
            catch
            {
                // Session déjà fermée : le redimensionnement n'a plus de destinataire.
            }
        });
    }

    /// <summary>Rapports du terminal (DSR, DA…) à renvoyer au serveur.</summary>
    private void OnTerminalResponse(object? sender, byte[] data) => _ = SendRawAsync(data);

    /// <summary>Écrit un message local dans le terminal (sans passer par le serveur).</summary>
    private void WriteMessage(string message) =>
        Avalonia.Threading.Dispatcher.UIThread.Post(() => Terminal.Write($"\r\n{message}\r\n"));

    public void Dispose()
    {
        Terminal.SizeChanged -= OnTerminalSizeChanged;
        Terminal.Response -= OnTerminalResponse;
        try
        {
            _shell?.Dispose();
            _client?.Disconnect();
            _client?.Dispose();
        }
        catch
        {
            // Déjà déconnecté.
        }
    }
}
