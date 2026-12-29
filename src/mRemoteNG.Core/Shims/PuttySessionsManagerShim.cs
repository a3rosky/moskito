// Shim Linux (Moskito) : PuttySessionsManager (lecteur de clé de registre PuTTY) est Windows.
// AbstractConnectionRecord référence le type convertisseur SessionList via un attribut.
using System.ComponentModel;

namespace mRemoteNG.Config.Putty
{
    public class PuttySessionsManager
    {
        public class SessionList : StringConverter
        {
        }
    }
}
