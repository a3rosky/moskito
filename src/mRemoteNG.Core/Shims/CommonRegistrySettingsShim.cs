// Shim Linux (Moskito) : les paramètres "polices d'entreprise" étaient lus dans le registre
// Windows. Sur Linux, tout est autorisé (la politique peut être réintroduite via les options).
namespace mRemoteNG.Config.Settings.Registry
{
    public static class CommonRegistrySettings
    {
        public static bool AllowCheckForUpdates { get; } = true;
        public static bool AllowCheckForUpdatesAutomatical { get; } = true;
        public static bool AllowCheckForUpdatesManual { get; } = true;
        public static bool AllowExportPasswords { get; } = true;
        public static bool AllowExportUsernames { get; } = true;
        public static bool AllowSavePasswords { get; } = true;
        public static bool AllowSaveUsernames { get; } = true;
        public static bool AllowLogging { get; } = true;
        public static bool AllowNotifications { get; } = true;
        public static bool AllowPopups { get; } = true;
    }
}
