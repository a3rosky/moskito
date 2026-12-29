// Shim Linux (Moskito) : le service de chargement complet (Putty sessions, providers DB)
// reste Windows ; le noyau portable n'a besoin que de l'état du fichier de connexions
// et du modèle d'arbre (utilisé par le convertisseur de tunnels SSH).
using mRemoteNG.Tree;

namespace mRemoteNG.Connection
{
    public class ConnectionsService
    {
        public bool IsConnectionsFileLoaded { get; set; }

        public ConnectionTreeModel ConnectionTreeModel { get; set; } = new();
    }
}
