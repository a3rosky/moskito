using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using mRemoteNG.Connection;
using Moskito.ViewModels;
using mRemoteNG.Connection.Protocol;

namespace Moskito.Sessions;

/// <summary>HTTP/HTTPS : ouverture dans le navigateur par défaut du système.</summary>
public partial class WebSessionViewModel : ViewModelBase
{
    public WebSessionViewModel(ConnectionInfo connection)
    {
        Connection = connection;
        string scheme = connection.Protocol == ProtocolType.HTTPS ? "https" : "http";
        string host = connection.Hostname;
        // Un host vide avec port 0 est une URL complète déjà fournie dans Hostname.
        string url = host.Contains("://", StringComparison.Ordinal)
            ? host
            : $"{scheme}://{host}:{connection.Port}";

        Url = url;
        Status = "Ouverture dans le navigateur par défaut…";

        try
        {
            ProcessStart(url);
            Status = "Page ouverte dans le navigateur par défaut.";
        }
        catch (Exception ex)
        {
            Status = $"Échec : {ex.Message}";
        }
    }

    public ConnectionInfo Connection { get; }

    public string Url { get; }

    [ObservableProperty]
    public partial string Status { get; set; }

    private static void ProcessStart(string url)
    {
        if (OperatingSystem.IsWindows())
        {
            // Windows : le ShellExecute du système ouvre le navigateur par défaut.
            System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo(url)
            {
                UseShellExecute = true
            });
            return;
        }

        System.Diagnostics.Process.Start(new System.Diagnostics.ProcessStartInfo("xdg-open", url)
        {
            UseShellExecute = false
        });
    }

    [RelayCommand]
    private void OpenAgain()
    {
        try
        {
            ProcessStart(Url);
            Status = "Page ouverte dans le navigateur par défaut.";
        }
        catch (Exception ex)
        {
            Status = $"Échec : {ex.Message}";
        }
    }
}
