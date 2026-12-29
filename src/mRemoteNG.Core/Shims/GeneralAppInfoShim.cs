// Shim Linux (Moskito) : chemin d'installation de l'application (upstream = répertoire de l'exe).
namespace mRemoteNG.App.Info
{
    public static class GeneralAppInfo
    {
        public static string HomePath { get; } = System.AppContext.BaseDirectory;
    }
}
