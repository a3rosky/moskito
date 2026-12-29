using CommunityToolkit.Mvvm.ComponentModel;
using mRemoteNG.Connection;
using Moskito.ViewModels;
using mRemoteNG.Connection.Protocol;

namespace Moskito.Sessions;

/// <summary>Protocoles non pris en charge par le MVP (PowerShell, WSL, ICA, AnyDesk…).</summary>
public partial class UnsupportedSessionViewModel : ViewModelBase
{
    public UnsupportedSessionViewModel(ConnectionInfo connection)
    {
        Connection = connection;
        Message =
            $"Le protocole {connection.Protocol} n'est pas encore pris en charge par Moskito.\n" +
            "Protocoles disponibles : SSH, RDP, VNC/ARD, HTTP/HTTPS, Telnet, Rlogin, RAW.\n" +
            "PowerShell, WSL, ICA (Citrix) et AnyDesk sont prévus hors MVP.";
    }

    public ConnectionInfo Connection { get; }

    [ObservableProperty]
    public partial string Message { get; set; }
}
