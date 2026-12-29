using System.Linq;
using mRemoteNG.Config.Serializers.ConnectionSerializers.Xml;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Tree;
using Xunit;

namespace mRemoteNG.Core.Tests;

/// <summary>
/// Régression : un mot de passe stocké en clair (fichier édité à la main) ne doit pas
/// faire échouer la lecture du nœud — sinon Protocol/Port, lus après le déchiffrement,
/// resteraient aux valeurs par défaut (RDP/3389) et le nœud serait corrompu.
/// </summary>
public class PlaintextPasswordTests
{
    private const string NodeAttributes =
        """Name="Con1" Type="Connection" Descr="" Icon="mRemoteNG" Panel="General" Username="bob" """ +
        """Hostname="10.0.0.5" Protocol="SSH2" Port="2222" """ +
        """ConnectToConsole="False" UseCredSsp="True" RenderingEngine="IE" Colors="Colors16Bit" """ +
        """Resolution="FitToWindow" RedirectSound="DoNotPlay" Connected="False" """;

    private static string BuildFile(string passwordAttribute)
    {
        string node = $"<Node {NodeAttributes}Password=\"{passwordAttribute}\" />";
        return """
               <?xml version="1.0" encoding="utf-8"?>
               <Connections Name="Connections" Export="False" EncryptionEngine="AES" BlockCipherMode="GCM" KdfIterations="1000" FullFileEncryption="False" Protected="8LmIO3+MWBY0zTmfjfOEdCGxhTAwnlohb1veTGNZFt6lAYvY2UOzWyjVzkx6V93smpbP0ZOuexN15u7rvwJEjawC" ConfVersion="2.6">
               """ + node + "\n</Connections>";
    }

    [Fact]
    public void PlaintextPassword_DoesNotCorruptProtocolAndPort()
    {
        ConnectionTreeModel model = new XmlConnectionsDeserializer().Deserialize(BuildFile("secret-en-clair"));

        ConnectionInfo connection = model.GetRecursiveChildList().Single(c => c.Name == "Con1");
        Assert.Equal(ProtocolType.SSH2, connection.Protocol);
        Assert.Equal(2222, connection.Port);
        Assert.Equal("10.0.0.5", connection.Hostname);
        Assert.Equal("bob", connection.Username);
    }

    [Fact]
    public void EncryptedPassword_StillDecrypts()
    {
        // Mot de passe chiffré avec la clé racine par défaut (fichier de test amont).
        ConnectionTreeModel model = new XmlConnectionsDeserializer().Deserialize(BuildFile(string.Empty));

        ConnectionInfo connection = model.GetRecursiveChildList().Single(c => c.Name == "Con1");
        Assert.Equal(ProtocolType.SSH2, connection.Protocol);
        Assert.Equal(2222, connection.Port);
        Assert.Equal(string.Empty, connection.Password);
    }
}
