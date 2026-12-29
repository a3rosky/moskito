using System.Collections.ObjectModel;
using System.Diagnostics;
using System.Net.Sockets;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using CommunityToolkit.Mvvm.ComponentModel;
using Moskito.Sessions;

namespace Moskito.ViewModels;

/// <summary>
/// Source optionnelle de métriques de session exposée par un backend (RDP,
/// terminal…) : taille du rendu et octets transférés. Absente → le panneau
/// affiche « — » plutôt que d'inventer une valeur.
/// </summary>
public interface ISessionMetrics
{
    (int Width, int Height)? ViewportSize { get; }
    long BytesIn { get; }
    long BytesOut { get; }
}

/// <summary>Carte d'information du panneau Session (libellé + valeur + icône).</summary>
public partial class InfoChip : ObservableObject
{
    private static readonly IBrush NormalBrush = new SolidColorBrush(Color.Parse("#1B1F27"));
    private static readonly IBrush WarningValueBrush = new SolidColorBrush(Color.Parse("#C0392B"));

    public InfoChip(string label, string icon, string value = "—")
    {
        Label = label;
        Icon = Icons.Tool(icon);
        Value = value;
    }

    public string Label { get; }
    public Bitmap? Icon { get; }

    [ObservableProperty]
    public partial string Value { get; set; } = "—";

    /// <summary>Vrai : la valeur mérite l'attention (clair, injoignable…).</summary>
    [ObservableProperty]
    public partial bool IsWarning { get; set; }

    /// <summary>Couleur du texte de la valeur (rouge si avertissement).</summary>
    public IBrush ValueBrush => IsWarning ? WarningValueBrush : NormalBrush;

    partial void OnIsWarningChanged(bool value) => OnPropertyChanged(nameof(ValueBrush));
}

/// <summary>Badge « paramètre actif » (redirections, options RDP…).</summary>
public sealed record InfoBadge(string Label, bool IsOn)
{
    public IBrush BadgeBackground { get; } = new SolidColorBrush(
        Color.Parse(IsOn ? "#EAF3FB" : "#F0F1F3"));

    public IBrush DotBrush { get; } = new SolidColorBrush(
        Color.Parse(IsOn ? "#007ACC" : "#B6BCC6"));
}

/// <summary>
/// Panneau « Session » : affichage dynamique des informations de la session
/// en cours (hôte, utilisateur, latence, débit, durée, paramètres actifs…),
/// rafraîchi en continu. Remplace l'ancien panneau Config.
/// </summary>
public partial class SessionInfoViewModel : ViewModelBase, IDisposable
{
    private TabViewModel? _tab;
    private DateTime _openedUtc;
    private long _lastBytesIn, _lastBytesOut;
    private DateTime _lastSampleUtc;
    private long _bytesInPerSec, _bytesOutPerSec;
    private bool _probing;

    public ObservableCollection<InfoChip> Chips { get; } = [];
    public ObservableCollection<InfoBadge> Badges { get; } = [];

    [ObservableProperty]
    public partial bool IsEmpty { get; set; } = true;

    [ObservableProperty]
    public partial string Title { get; set; } = string.Empty;

    [ObservableProperty]
    public partial string Subtitle { get; set; } = string.Empty;

    [ObservableProperty]
    public partial string StatusText { get; set; } = "Aucune session";

    [ObservableProperty]
    public partial string StatusColor { get; set; } = "#8C95A4";

    [ObservableProperty]
    public partial Bitmap? ProtocolIcon { get; set; }

    private InfoChip ChipHote = null!, ChipPort = null!, ChipUser = null!, ChipDomaine = null!,
        ChipResolution = null!, ChipLatence = null!, ChipDebit = null!, ChipDuree = null!,
        ChipChiffrement = null!;

    /// <summary>Attache la vue à l'onglet courant (null : état vide).</summary>
    public void Attach(TabViewModel? tab)
    {
        _tab = tab;
        Chips.Clear();
        Badges.Clear();

        if (tab == null)
        {
            IsEmpty = true;
            Title = string.Empty;
            StatusText = "Aucune session";
            StatusColor = "#8C95A4";
            ProtocolIcon = null;
            RaiseLayoutChanged();
            return;
        }

        IsEmpty = false;
        _openedUtc = tab.CreatedUtc;
        _lastSampleUtc = DateTime.UtcNow;
        _lastBytesIn = _lastBytesOut = 0;

        var c = tab.SessionTarget;
        Title = tab.Title;
        Subtitle = $"{c.Protocol} — {c.Hostname}:{c.Port}";
        ProtocolIcon = Icons.ForConnection(tab.Connection, 32);

        ChipHote = new InfoChip("Hôte", "Monitor_16x", c.Hostname);
        ChipPort = new InfoChip("Port", "Schema_16x", c.Port.ToString());
        ChipUser = new InfoChip("Utilisateur", "Key_16x",
            string.IsNullOrEmpty(c.Username) ? "—" : c.Username);
        ChipDomaine = new InfoChip("Domaine", "Property_16x",
            string.IsNullOrEmpty(c.Domain) ? "—" : c.Domain);
        ChipResolution = new InfoChip("Résolution", "Resize_16x");
        ChipLatence = new InfoChip("Latence", "Test_16x");
        ChipDebit = new InfoChip("Débit", "SyncArrow_16x");
        ChipDuree = new InfoChip("Durée", "StatusInformation_16x");
        ChipChiffrement = new InfoChip("Chiffrement", "Lock_16x", EncryptionOf(c.Protocol));
        if (ChipChiffrement.Value.StartsWith("Aucun", StringComparison.Ordinal))
            ChipChiffrement.IsWarning = true;

        foreach (InfoChip chip in new[] { ChipHote, ChipPort, ChipUser, ChipDomaine,
                     ChipResolution, ChipLatence, ChipDebit, ChipDuree, ChipChiffrement })
            Chips.Add(chip);

        BuildBadges(c);
        UpdateTick();
        RaiseLayoutChanged();
    }

    /// <summary>Cartes « paramètres actifs » : redirections et options effectives.</summary>
    private void BuildBadges(mRemoteNG.Connection.ConnectionInfo c)
    {
        void Add(string label, bool on) => Badges.Add(new InfoBadge(label, on));

        Add("Presse-papier", c.RedirectClipboard);
        Add("Clavier (touches)", c.RedirectKeys);
        Add("Imprimantes", c.RedirectPrinters);
        Add("Ports COM/LPT", c.RedirectPorts);
        Add("Cartes à puce", c.RedirectSmartCards);
        Add("Disques", !c.RedirectDiskDrives.ToString().Equals("None", StringComparison.OrdinalIgnoreCase));
        Add("Audio", !c.RedirectSound.ToString().Equals("DoNotPlay", StringComparison.OrdinalIgnoreCase));
        Add("Résolution dynamique", c.Protocol == mRemoteNG.Connection.Protocol.ProtocolType.RDP);
    }

    /// <summary>
    /// Hauteur idéale du panneau selon son contenu (auto-ajustement) : en-tête +
    /// rangées de chips (2 colonnes) + badges, bornée par la fenêtre.
    /// </summary>
    public double DesiredHeight
    {
        get
        {
            if (IsEmpty) return 150;
            int chipRows = (Chips.Count + 1) / 2;
            int badgeRows = (Badges.Count + 3) / 4;
            return 70 + chipRows * 54 + 26 + badgeRows * 28;
        }
    }

    /// <summary>Levé après chaque (ré)attache : la vue ajuste la hauteur du panneau.</summary>
    private void RaiseLayoutChanged() => OnPropertyChanged(nameof(DesiredHeight));

    private static string EncryptionOf(mRemoteNG.Connection.Protocol.ProtocolType protocol) => protocol switch
    {
        mRemoteNG.Connection.Protocol.ProtocolType.RDP or
        mRemoteNG.Connection.Protocol.ProtocolType.ARD => "TLS (FreeRDP)",
        mRemoteNG.Connection.Protocol.ProtocolType.SSH1 or
        mRemoteNG.Connection.Protocol.ProtocolType.SSH2 or
        mRemoteNG.Connection.Protocol.ProtocolType.Terminal => "SSH-2 (chiffré)",
        mRemoteNG.Connection.Protocol.ProtocolType.HTTPS => "TLS",
        mRemoteNG.Connection.Protocol.ProtocolType.HTTP => "Aucun (clair)",
        mRemoteNG.Connection.Protocol.ProtocolType.Telnet or
        mRemoteNG.Connection.Protocol.ProtocolType.Rlogin or
        mRemoteNG.Connection.Protocol.ProtocolType.RAW => "Aucun (clair)",
        _ => "Selon le protocole"
    };

    // ----- Rafraîchissement (1 s : durée/statut ; 10 s : latence) -----

    private int _tick;

    /// <summary>Appelé par la vue (timer UI) — met à jour les valeurs vivantes.</summary>
    public void UpdateTick()
    {
        if (_tab == null) return;
        _tick++;

        // Statut et durée
        if (_tab.Session is ExternalSessionViewModel external)
        {
            StatusText = external.IsRunning ? "● Session en cours" : "● Session terminée";
            StatusColor = external.IsRunning ? "#2ECC71" : "#8C95A4";
        }
        else
        {
            StatusText = "● Session ouverte";
            StatusColor = "#2ECC71";
        }

        ChipDuree.Value = FormatDuration(DateTime.UtcNow - _openedUtc);

        // Métriques fournies par le backend (taille, octets) si disponibles
        if (_tab.Session is ISessionMetrics metrics)
        {
            if (metrics.ViewportSize is { } size)
                ChipResolution.Value = $"{size.Width} × {size.Height}";

            DateTime now = DateTime.UtcNow;
            double seconds = (now - _lastSampleUtc).TotalSeconds;
            if (seconds >= 1)
            {
                _bytesInPerSec = (long)((metrics.BytesIn - _lastBytesIn) / seconds);
                _bytesOutPerSec = (long)((metrics.BytesOut - _lastBytesOut) / seconds);
                _lastBytesIn = metrics.BytesIn;
                _lastBytesOut = metrics.BytesOut;
                _lastSampleUtc = now;
            }
            ChipDebit.Value = $"{FormatRate(_bytesInPerSec)} ↓ · {FormatRate(_bytesOutPerSec)} ↑";
        }

        // Latence : sonde TCP toutes les 10 s (jamais bloquante)
        if (_tick % 10 == 1) _ = ProbeLatencyAsync();
    }

    private async Task ProbeLatencyAsync()
    {
        if (_probing || _tab == null) return;
        _probing = true;
        string host = _tab.SessionTarget.Hostname;
        int port = _tab.SessionTarget.Port;
        try
        {
            Stopwatch chrono = Stopwatch.StartNew();
            using TcpClient client = new();
            Task connect = client.ConnectAsync(host, port);
            if (await Task.WhenAny(connect, Task.Delay(3000)) == connect && client.Connected)
            {
                chrono.Stop();
                ChipLatence.Value = $"{chrono.ElapsedMilliseconds} ms";
                ChipLatence.IsWarning = chrono.ElapsedMilliseconds > 250;
            }
            else
            {
                ChipLatence.Value = "injoignable";
                ChipLatence.IsWarning = true;
            }
        }
        catch
        {
            ChipLatence.Value = "injoignable";
            ChipLatence.IsWarning = true;
        }
        finally
        {
            _probing = false;
        }
    }

    private static string FormatDuration(TimeSpan elapsed)
    {
        if (elapsed.TotalHours >= 1)
            return $"{(int)elapsed.TotalHours} h {elapsed.Minutes:00} min";
        if (elapsed.TotalMinutes >= 1)
            return $"{elapsed.Minutes} min {elapsed.Seconds:00} s";
        return $"{elapsed.Seconds} s";
    }

    private static string FormatRate(long bytesPerSec)
    {
        if (bytesPerSec < 1024) return $"{bytesPerSec} o/s";
        if (bytesPerSec < 1024 * 1024) return $"{bytesPerSec / 1024.0:0.#} Ko/s";
        return $"{bytesPerSec / (1024.0 * 1024.0):0.#} Mo/s";
    }

    public void Dispose()
    {
        _tab = null;
        Chips.Clear();
        Badges.Clear();
    }
}
