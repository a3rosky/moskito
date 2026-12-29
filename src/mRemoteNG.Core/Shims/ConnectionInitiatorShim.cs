// Shim Linux (Moskito) : l'amorçage des connexions est délégué à l'UI Avalonia via l'événement
// ConnectionRequested. Le noyau (clics dans l'arbre, outils externes) ne connaît pas les fenêtres.
using System;
using System.Collections.Generic;
using mRemoteNG.Container;

namespace mRemoteNG.Connection
{
    public interface IConnectionInitiator
    {
        event Action<ConnectionInfo, ConnectionInfo.Force> ConnectionRequested;

        IEnumerable<string> ActiveConnections { get; }

        void OpenConnection(ConnectionInfo connectionInfo, ConnectionInfo.Force force = ConnectionInfo.Force.None);

        void OpenConnection(ContainerInfo containerInfo, ConnectionInfo.Force force = ConnectionInfo.Force.None);

        bool SwitchToOpenConnection(ConnectionInfo connectionInfo);
    }

    public class ConnectionInitiator : IConnectionInitiator
    {
        public event Action<ConnectionInfo, ConnectionInfo.Force> ConnectionRequested;

        public IEnumerable<string> ActiveConnections => Array.Empty<string>();

        public void OpenConnection(ConnectionInfo connectionInfo, ConnectionInfo.Force force = ConnectionInfo.Force.None)
        {
            if (connectionInfo == null) return;
            ConnectionRequested?.Invoke(connectionInfo, force);
        }

        public void OpenConnection(ContainerInfo containerInfo, ConnectionInfo.Force force = ConnectionInfo.Force.None)
        {
            if (containerInfo == null) return;
            OpenChildren(containerInfo, force);
        }

        private void OpenChildren(ContainerInfo containerInfo, ConnectionInfo.Force force)
        {
            foreach (ConnectionInfo child in containerInfo.Children)
            {
                if (child is ContainerInfo subContainer)
                {
                    OpenChildren(subContainer, force);
                }
                else
                {
                    ConnectionRequested?.Invoke(child, force);
                }
            }
        }

        public bool SwitchToOpenConnection(ConnectionInfo connectionInfo)
        {
            // L'UI Moskito n'expose pas encore l'onglet actif au noyau : ouverture simple.
            OpenConnection(connectionInfo);
            return false;
        }
    }
}
