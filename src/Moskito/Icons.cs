using Avalonia.Media.Imaging;
using Avalonia.Platform;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using mRemoteNG.Tree.Root;

namespace Moskito;

/// <summary>
/// Accès aux icônes de connexion (PNG 16/32 px générés depuis Assets/Icons/*.ico),
/// avec cache : une icône n'est décodée qu'une seule fois pour toute la vie de l'app.
/// Même rôle que le ImageList 16 px de mRemoteNG.
/// </summary>
public static class Icons
{
    private static readonly Dictionary<(string Name, int Size), Bitmap?> Cache = new();

    /// <summary>
    /// Icône pour un nom de la liste <see cref="EmbeddedIcons.Names"/> (ex. « Remote Desktop »).
    /// Retourne null si l'icône est inconnue (l'appelant masque alors l'image).
    /// </summary>
    /// <param name="iconName">Nom de l'icône porté par ConnectionInfo.Icon.</param>
    /// <param name="size">16 (arbre, onglets, barre d'outils) ou 32 (forte densité).</param>
    public static Bitmap? Get(string? iconName, int size = 16)
    {
        if (string.IsNullOrWhiteSpace(iconName)) return null;

        (string, int) key = (iconName, size);
        if (Cache.TryGetValue(key, out Bitmap? cached)) return cached;

        Bitmap? bitmap = null;
        try
        {
            // Les noms contiennent des espaces (« Remote Desktop ») : on les remplace
            // par des underscores pour obtenir un chemin d'asset URI sans échappement.
            string file = iconName.Replace(' ', '_') + ".png";
            Uri uri = new($"avares://Moskito/Assets/Icons{size}/{file}");
            if (AssetLoader.Exists(uri))
            {
                using Stream stream = AssetLoader.Open(uri);
                bitmap = new Bitmap(stream);
            }
        }
        catch
        {
            bitmap = null;
        }

        Cache[key] = bitmap;
        return bitmap;
    }

    /// <summary>Vrai si une icône portant ce nom existe dans les ressources.</summary>
    public static bool Exists(string? iconName) => Get(iconName) != null;

    // ----- Résolution par défaut : dossier / protocole (jamais d'icône mRemote) -----

    /// <summary>Noms d'icônes historiques de mRemoteNG = « icône automatique ».</summary>
    public static bool IsAutoIcon(string? icon) =>
        string.IsNullOrWhiteSpace(icon) ||
        icon.Equals("mRemote", StringComparison.OrdinalIgnoreCase) ||
        icon.Equals("mRemoteNG", StringComparison.OrdinalIgnoreCase);

    /// <summary>
    /// Icône à afficher pour un nœud/onglet : l'icône explicite si elle existe,
    /// sinon l'icône du dossier (📁) ou celle du protocole (RDP, SSH, Telnet…).
    /// La racine « Connections » porte le logo Moskito.
    /// </summary>
    public static Bitmap? ForConnection(ConnectionInfo? info, int size = 16)
    {
        if (info == null) return null;

        if (!IsAutoIcon(info.Icon) && Exists(info.Icon))
            return Get(info.Icon, size);

        if (info is RootNodeInfo)
            return Get("Moskito", size);

        if (info is ContainerInfo)
            return Get("Folder", size);

        return Get(ProtocolIconName(info.Protocol), size) ?? Get("Workstation", size);
    }

    /// <summary>Nom d'icône par défaut d'un protocole (tuiles de l'ensemble embarqué).</summary>
    public static string ProtocolIconName(ProtocolType protocol) => protocol switch
    {
        ProtocolType.RDP => "Remote Desktop",
        ProtocolType.ARD => "Apple",
        ProtocolType.SSH1 or ProtocolType.SSH2 => "SSH",
        ProtocolType.Terminal => "Console",
        ProtocolType.Telnet or ProtocolType.Rlogin or ProtocolType.RAW => "Telnet",
        ProtocolType.HTTP or ProtocolType.HTTPS => "Web Server",
        ProtocolType.VNC => "VNC",
        ProtocolType.PowerShell => "PowerShell",
        ProtocolType.WSL => "WSL",
        ProtocolType.AnyDesk => "Workstation",
        _ => "Console"
    };

    // ----- Icônes d'interface (Assets/Toolbar : extraites de l'upstream mRemoteNG) -----

    private static readonly Dictionary<string, Bitmap?> ToolCache = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>
    /// Icône 16 px d'une barre d'outils (ex. « AddItem_16x », « Close_16x »),
    /// telle que fournie par mRemoteNG dans son dossier Resources.
    /// </summary>
    public static Bitmap? Tool(string? name)
    {
        if (string.IsNullOrWhiteSpace(name)) return null;
        if (ToolCache.TryGetValue(name, out Bitmap? cached)) return cached;

        Bitmap? bitmap = null;
        try
        {
            Uri uri = new($"avares://Moskito/Assets/Toolbar/{name}.png");
            if (AssetLoader.Exists(uri))
            {
                using Stream stream = AssetLoader.Open(uri);
                bitmap = new Bitmap(stream);
            }
        }
        catch
        {
            bitmap = null;
        }

        ToolCache[name] = bitmap;
        return bitmap;
    }
}
