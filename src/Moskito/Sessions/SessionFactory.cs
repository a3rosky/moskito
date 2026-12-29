using System.Diagnostics;
using mRemoteNG.Connection;
using Moskito.ViewModels;
using mRemoteNG.Connection.Protocol;

namespace Moskito.Sessions;

/// <summary>Choisit le backend de session adapté au protocole de la connexion.</summary>
public static class SessionFactory
{
    /// <summary>
    /// @param password mot de passe de la session (fichier ou saisi à l'ouverture ;
    /// jamais stocké). Null = utiliser connection.Password.
    /// </summary>
    public static ViewModelBase Create(ConnectionInfo connection, string? password = null)
    {
        string effectivePassword = string.IsNullOrEmpty(password) ? connection.Password ?? "" : password;

        return connection.Protocol switch
        {
            ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal =>
                CreateTerminalSession(connection, effectivePassword),

            ProtocolType.RDP =>
                CreateRdpSession(connection, effectivePassword),

            ProtocolType.VNC or ProtocolType.ARD =>
                CreateVncSession(connection),

            ProtocolType.HTTP or ProtocolType.HTTPS =>
                new WebSessionViewModel(connection),

            ProtocolType.Telnet or ProtocolType.Rlogin or ProtocolType.RAW =>
                CreateTerminalSession(connection, effectivePassword),

            _ => new UnsupportedSessionViewModel(connection)
        };
    }

    /// <summary>
    /// RDP : FreeRDP intégré à l'onglet sous Linux ; sous Windows, l'outil standard
    /// du système — **mstsc** — en fenêtre séparée (aucune dépendance à installer).
    /// Ligne de commande <c>/v:</c> plutôt qu'un fichier .rdp : les fichiers non
    /// signés déclenchent l'avertissement « éditeur inconnu ». Les identifiants
    /// sont pré-posés dans le Gestionnaire d'identifiants (cmdkey TERMSRV/&lt;hôte&gt;)
    /// pour esquiver la demande de vérification d'identité.
    /// </summary>
    private static ViewModelBase CreateRdpSession(ConnectionInfo connection, string password)
    {
        if (OperatingSystem.IsWindows())
        {
            Action? cleanup = null;

            if (!string.IsNullOrEmpty(connection.Username))
            {
                // cmdkey : identifiants enregistrés pour TERMSRV/<hôte> — mstsc les
                // utilise silencieusement ; purgés à la fin de la session.
                SaveRdpCredential(connection.Hostname, connection.Username, password, connection.Domain);
                cleanup = () => DeleteRdpCredential(connection.Hostname);
            }

            return new ExternalSessionViewModel(connection, "Bureau à distance (mstsc)",
                FindExecutable("mstsc") ?? "mstsc",
                [$"/v:{connection.Hostname}:{connection.Port}"],
                requireParentWindow: false, autoCloseOnSessionEnd: true, onDisposed: cleanup);
        }

        return new RdpSessionViewModel(connection, password);
    }

    /// <summary>Enregistre les identifiants mstsc dans le Gestionnaire d'identifiants Windows.</summary>
    private static void SaveRdpCredential(string host, string user, string password, string domain)
    {
        try
        {
            string account = string.IsNullOrEmpty(domain) ? user : $"{domain}\\{user}";
            Process.Start(new ProcessStartInfo("cmdkey",
                $"/generic:TERMSRV/{host} /user:{account} /pass:{password}")
            {
                UseShellExecute = false,
                CreateNoWindow = true
            })?.WaitForExit(5000);
        }
        catch
        {
        }
    }

    /// <summary>Supprime les identifiants mstsc enregistrés (fin de session).</summary>
    private static void DeleteRdpCredential(string host)
    {
        try
        {
            Process.Start(new ProcessStartInfo("cmdkey", $"/delete:TERMSRV/{host}")
            {
                UseShellExecute = false,
                CreateNoWindow = true
            })?.WaitForExit(5000);
        }
        catch
        {
        }
    }


    /// <summary>
    /// Terminal : shell intégré (PTY VT100) partout ; sous Windows, **PuTTY** est
    /// lancé s'il est installé (outil de référence), sinon le terminal intégré.
    /// </summary>
    private static ViewModelBase CreateTerminalSession(ConnectionInfo connection, string password)
    {
        bool ssh = connection.Protocol is ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal;

        if (OperatingSystem.IsWindows())
        {
            string? putty = FindExecutable("putty") ?? FindExecutable("putty.exe");
            if (putty != null)
            {
                List<string> args = ssh
                    ? ["-ssh", connection.Hostname, "-P", connection.Port.ToString()]
                    : ["-telnet", connection.Hostname, "-P", connection.Port.ToString()];
                if (!string.IsNullOrEmpty(connection.Username)) args.Add("-l"); args.Add(connection.Username);
                return new ExternalSessionViewModel(connection, "PuTTY", putty, [.. args],
                    requireParentWindow: false, autoCloseOnSessionEnd: true);
            }
            // PuTTY absent : terminal intégré (SSH.NET / sockets), comme sous Linux.
        }

        return ssh
            ? new SshSessionViewModel(connection, password)
            : new TelnetSessionViewModel(connection);
    }

    /// <summary>VNC : TigerVNC s'il est présent, sinon les visionneuses Windows courantes.</summary>
    private static ViewModelBase CreateVncSession(ConnectionInfo connection)
    {
        string target = FormatVncTarget(connection);
        if (OperatingSystem.IsWindows())
        {
            string? viewer = FindExecutable("tvnviewer") ?? FindExecutable("vncviewer");
            if (viewer != null)
                return new ExternalSessionViewModel(connection, "VNC", viewer, [target],
                    requireParentWindow: false, autoCloseOnSessionEnd: true);
        }

        return new ExternalSessionViewModel(connection, "TigerVNC",
            FindExecutable("vncviewer") ?? "vncviewer", [target]);
    }

    internal static string FindRdpViewer()
    {
        if (OperatingSystem.IsWindows())
        {
            // FreeRDP Windows : wfreerdp3.exe (récent) ou wfreerdp.exe.
            return FindExecutable("wfreerdp3") ?? FindExecutable("wfreerdp") ?? "wfreerdp3";
        }

        // FreeRDP 3 s'appelle xfreerdp3 sur les distributions récentes (Linux Mint 22).
        return FindExecutable("xfreerdp3") ?? FindExecutable("xfreerdp") ?? "xfreerdp3";
    }

    private static string? FindExecutable(string name)
    {
        foreach (string dir in (Environment.GetEnvironmentVariable("PATH") ?? "").Split(':', StringSplitOptions.RemoveEmptyEntries))
        {
            string candidate = Path.Combine(dir, name);
            if (File.Exists(candidate)) return candidate;
        }
        return null;
    }

    internal static string[] BuildRdpArgs(ConnectionInfo connection, string password)
    {
        List<string> args = [$"/v:{connection.Hostname}:{connection.Port}"];
        if (!string.IsNullOrEmpty(connection.Username))
        {
            args.Add($"/u:{connection.Username}");
            if (!string.IsNullOrEmpty(connection.Domain)) args.Add($"/d:{connection.Domain}");
        }
        if (!string.IsNullOrEmpty(password)) args.Add($"/p:{password}");
        // Certificat : /cert:ignore accepte sans vérification (overrule total, y compris le
        // .pem déjà enregistré). /cert:tofu refusait la connexion si l'empreinte du serveur
        // avait changé depuis la première connexion (cas réel : "Host key has changed"
        // → annulation NLA → code 145). Un vrai suivi d'empreintes viendra après le MVP.
        args.Add("/cert:ignore");
        // Redimensionnement dynamique : la session suit la taille de la fenêtre FreeRDP.
        args.Add("/dynamic-resolution");
        return args.ToArray();
    }

    private static string FormatVncTarget(ConnectionInfo connection)
    {
        // TigerVNC accepte host::port (double séparateur pour le port explicite).
        return $"{connection.Hostname}::{connection.Port}";
    }
}
