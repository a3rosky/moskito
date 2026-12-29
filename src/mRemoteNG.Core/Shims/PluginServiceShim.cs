// Shim Linux (Moskito) : le PluginService upstream charge des assemblies WinForms (WeifenLuo...).
// Le MVP démarre sans plugins ; les contrats restent ouverts pour plus tard.
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using mRemoteNG.Connection;
using mRemoteNG.PluginContracts;

namespace mRemoteNG.Plugins
{
    public sealed class PluginService
    {
        public IEnumerable<ConnectionPropertyDefinition> GetConnectionPropertyDefinitions(ConnectionInfo connectionInfo)
        {
            yield break;
        }

        public Task ResolveConnectionAddressAsync(ConnectionInfo connectionInfo, CancellationToken cancellationToken = default)
        {
            return Task.CompletedTask;
        }
    }
}
