namespace Moskito;

/// <summary>
/// État du tutoriel de premier démarrage (fichier marqueur dans le profil).
/// Volontairement hors AppOptions : indépendant du fichier d'options, zéro
/// migration si le format d'options change.
/// </summary>
public static class TourState
{
    private static string MarkerPath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "Moskito", "tour-done");

    /// <summary>Vrai : le guide a déjà été suivi (ou fermé volontairement).</summary>
    public static bool IsDone
    {
        get
        {
            try { return File.Exists(MarkerPath); }
            catch { return true; } // en cas de doute, ne pas harceler l'utilisateur
        }
    }

    /// <summary>Marque le guide comme terminé (« ne plus afficher »).</summary>
    public static void MarkDone()
    {
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(MarkerPath)!);
            File.WriteAllText(MarkerPath, DateTime.UtcNow.ToString("O"));
        }
        catch
        {
            // Non bloquant : le guide sera simplement reproposé.
        }
    }
}
