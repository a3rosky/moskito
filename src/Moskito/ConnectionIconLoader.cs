using mRemoteNG.Connection;

namespace Moskito;

/// <summary>
/// Remplit <see cref="ConnectionIcon.Icons"/> avec les noms des icônes embarquées
/// (Assets/Icons/*.ico) — même rôle que le ConnectionIconLoader de l'upstream,
/// mais sans dépendance à un dossier d'installation.
/// </summary>
public static class ConnectionIconLoader
{
    public static void Load()
    {
        try
        {
            if (EmbeddedIcons.Names.Length > 0)
                ConnectionIcon.Icons = EmbeddedIcons.Names;
        }
        catch
        {
            // Non fatal : la liste d'icônes restera vide (pas de dropdown).
        }
    }
}
