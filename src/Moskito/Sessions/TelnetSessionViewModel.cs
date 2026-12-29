using System.Net.Sockets;
using System.Text;
using CommunityToolkit.Mvvm.ComponentModel;
using mRemoteNG.Connection;
using Moskito.Sessions.Terminal;
using Moskito.ViewModels;
using ProtocolType = mRemoteNG.Connection.Protocol.ProtocolType;

namespace Moskito.Sessions;

/// <summary>
/// Session Telnet/Rlogin/RAW intégrée dans l'onglet : socket direct vers la cible,
/// affichée dans le terminal intégré <see cref="TerminalEmulator"/> (saisie octet
/// par octet, applications interactives supportées). La négociation d'options
/// telnet reste minimale (refus poli des options) — suffisant pour les serveurs
/// courants — et les octets IAC sont filtrés même coupés entre deux lectures.
/// </summary>
public partial class TelnetSessionViewModel : ViewModelBase, ITerminalSession, ISessionMetrics, IDisposable
{
    private readonly ConnectionInfo _connection;
    private TcpClient? _client;
    private NetworkStream? _stream;

    // État de la négociation telnet (robuste aux séquences coupées en cours de lecture).
    private enum TelnetState { Data, Iac, Option, Subnegotiation, SubnegotiationIac }

    private TelnetState _telnetState = TelnetState.Data;
    private byte _telnetCommand;

    public TelnetSessionViewModel(ConnectionInfo connection)
    {
        _connection = connection;
        Status = "Connexion en cours…";
        Terminal.SizeChanged += OnTerminalSizeChanged;
        Terminal.Response += OnTerminalResponse;
        _ = ConnectAsync();
    }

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

    private int Port => _connection.Protocol switch
    {
        ProtocolType.Rlogin => 513,
        _ => _connection.Port <= 0 ? 23 : _connection.Port
    };

    private async Task ConnectAsync()
    {
        try
        {
            _client = new TcpClient();
            await _client.ConnectAsync(_connection.Hostname, Port);
            _stream = _client.GetStream();

            IsConnected = true;
            Status = $"Connecté à {_connection.Hostname}:{Port} ({_connection.Protocol})";
            WriteMessage($"[Connecté à {_connection.Hostname}:{Port}]");

            _ = Task.Run(ReadLoopAsync);
        }
        catch (Exception ex)
        {
            Status = $"Échec de connexion : {ex.Message}";
            WriteMessage(ex.Message);
            IsConnected = false;
        }
    }

    private async Task ReadLoopAsync()
    {
        byte[] buffer = new byte[8192];
        List<byte> text = [];
        try
        {
            while (_client is { Connected: true } && _stream != null)
            {
                int read = await _stream.ReadAsync(buffer);
                if (read <= 0) break;
                Interlocked.Add(ref _bytesIn, read);

                text.Clear();
                for (int i = 0; i < read; i++)
                {
                    byte b = buffer[i];
                    switch (_telnetState)
                    {
                        case TelnetState.Data:
                            if (b == 255) _telnetState = TelnetState.Iac; // IAC
                            else text.Add(b);
                            break;

                        case TelnetState.Iac:
                            switch (b)
                            {
                                case 255: // IAC échappé : 0xFF littéral dans le flux
                                    text.Add(255);
                                    _telnetState = TelnetState.Data;
                                    break;
                                case 251 or 252 or 253 or 254: // WILL/WONT/DO/DONT
                                    _telnetCommand = b;
                                    _telnetState = TelnetState.Option;
                                    break;
                                case 250: // SB : début de sous-négociation
                                    _telnetState = TelnetState.Subnegotiation;
                                    break;
                                default: // NOP, GA, IP… : ignorés
                                    _telnetState = TelnetState.Data;
                                    break;
                            }

                            break;

                        case TelnetState.Option:
                            // Refus poli : DO→WONT, WILL→DONT (le serveur continue sans l'option).
                            if (_telnetCommand == 253) await SendRawAsync([255, 252, b]);
                            else if (_telnetCommand == 251) await SendRawAsync([255, 254, b]);
                            _telnetState = TelnetState.Data;
                            break;

                        case TelnetState.Subnegotiation:
                            if (b == 255) _telnetState = TelnetState.SubnegotiationIac;
                            break;

                        case TelnetState.SubnegotiationIac:
                            _telnetState = b == 240 ? TelnetState.Data : TelnetState.Subnegotiation;
                            break;
                    }
                }

                // Tout le flux (séquences VT comprises) part vers l'émulateur.
                if (text.Count > 0)
                {
                    byte[] chunk = text.ToArray();
                    Avalonia.Threading.Dispatcher.UIThread.Post(() => Terminal.Feed(chunk));
                }
            }

            WriteMessage("[Session terminée]");
        }
        catch (Exception ex)
        {
            WriteMessage($"[Flux interrompu : {ex.Message}]");
        }

        Avalonia.Threading.Dispatcher.UIThread.Post(() =>
        {
            IsConnected = false;
            Status = "Session terminée.";
        });
    }

    /// <summary>Envoie des octets bruts (clavier terminal) — IAC échappé (0xFF→0xFF 0xFF).</summary>
    public async Task SendRawAsync(byte[] data)
    {
        if (_stream == null) return;
        Interlocked.Add(ref _bytesOut, data.Length);

        // 0xFF dans les données doit être doublé (protocole telnet).
        byte[] escaped = new byte[data.Length + data.Count(b => b == 255)];
        int j = 0;
        foreach (byte b in data)
        {
            escaped[j++] = b;
            if (b == 255) escaped[j++] = 255;
        }

        await _stream.WriteAsync(escaped);
        await _stream.FlushAsync();
    }

    /// <summary>Le terminal change de taille : rien à annoncer en telnet simple.</summary>
    private void OnTerminalSizeChanged(object? sender, EventArgs e) =>
        TerminalSize = $"{Terminal.Columns}×{Terminal.Rows}";

    /// <summary>Rapports du terminal (DSR…) : sans canal de réponse côté telnet simple.</summary>
    private void OnTerminalResponse(object? sender, byte[] data)
    {
    }

    /// <summary>Écrit un message local dans le terminal (sans passer par le serveur).</summary>
    private void WriteMessage(string message) =>
        Avalonia.Threading.Dispatcher.UIThread.Post(() => Terminal.Write($"\r\n{message}\r\n"));

    public void Dispose()
    {
        Terminal.SizeChanged -= OnTerminalSizeChanged;
        Terminal.Response -= OnTerminalResponse;
        try
        {
            _stream?.Dispose();
            _client?.Dispose();
        }
        catch
        {
            // Déjà fermé.
        }
    }
}
