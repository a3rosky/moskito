namespace Moskito;

/// <summary>
/// Affichage des chemins de fichiers : le répertoire personnel est abrégé en « ~ ».
/// Lisibilité ET anonymisation — les captures d'écran ne doivent jamais révéler
/// le nom d'utilisateur ou l'arborescence de la machine.
/// </summary>
public static class PathDisplay
{
    /// <summary>« /home/utilisateur/.config/Moskito/x.xml » → « ~/.config/Moskito/x.xml ».</summary>
    public static string Shorten(string? path)
    {
        if (string.IsNullOrEmpty(path)) return string.Empty;

        string home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        if (home.Length > 0 && path.StartsWith(home, StringComparison.Ordinal))
            return "~" + path[home.Length..];

        return path;
    }
}
