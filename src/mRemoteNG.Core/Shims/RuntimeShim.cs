// Shim Linux (Moskito) : remplace mRemoteNG.App.Runtime (upstream dépend de WinForms).
// Seuls les membres utilisés par le noyau portable sont conservés.
using System.Security;
using mRemoteNG.Connection;
using mRemoteNG.Messages;
using mRemoteNG.Plugins;
using mRemoteNG.Tools;

namespace mRemoteNG.App
{
    public static class Runtime
    {
        public static bool IsPortableEdition => false;

        // Branche "<=2.6" de la logique de gestion des identifiants : pas de Windows Credential Manager.
        public static bool UseCredentialManager => false;

        public static SecureString EncryptionKey { get; set; } = new();

        public static MessageCollector MessageCollector { get; } = new();

        public static ExternalToolsService ExternalToolsService { get; } = new();

        public static PluginService PluginService { get; } = new();

        public static ConnectionInitiator ConnectionInitiator { get; set; } = new();

        public static ConnectionsService ConnectionsService { get; } = new();
    }
}
