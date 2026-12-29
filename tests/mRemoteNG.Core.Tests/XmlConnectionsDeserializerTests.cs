using System.Globalization;
using System.Linq;
using mRemoteNG.App;
using mRemoteNG.Config.Serializers.ConnectionSerializers.Xml;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using mRemoteNG.Security;
using mRemoteNG.Security.SymmetricEncryption;
using mRemoteNG.Tree;
using mRemoteNG.Tree.Root;
using Xunit;

namespace mRemoteNG.Core.Tests;

/// <summary>
/// Phase 1 (critère de sortie) : le noyau portable doit importer un confCons.xml réel,
/// y compris la variante chiffrée en fichier complet (mot de passe "Password"),
/// et un aller-retour enregistrement/chargement doit rester cohérent.
/// </summary>
public class XmlConnectionsDeserializerTests
{
    private static string LoadFixture(string fileName)
    {
        return File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", fileName));
    }

    private static ConnectionTreeModel Deserialize(string xml, string password = null)
    {
        XmlConnectionsDeserializer deserializer = password == null
            ? new XmlConnectionsDeserializer()
            : new XmlConnectionsDeserializer(() => password.ConvertToSecureString());
        return deserializer.Deserialize(xml);
    }

    // ----- Fichier clair v2.6 (le plus courant) -----

    [Fact]
    public void PlainV26_RootNodeHasThreeChildren()
    {
        ConnectionTreeModel model = Deserialize(LoadFixture("confCons_v2_6.xml"));

        Assert.NotEmpty(model.RootNodes);
        Assert.Equal(3, model.RootNodes[0].Children.Count);
    }

    [Fact]
    public void PlainV26_FolderStructureIsPreserved()
    {
        ConnectionTreeModel model = Deserialize(LoadFixture("confCons_v2_6.xml"));
        ContainerInfo root = (ContainerInfo)model.RootNodes[0];

        ContainerInfo folder1 = root.Children.OfType<ContainerInfo>().Single(c => c.Name == "Folder1");
        Assert.Equal(3, folder1.Children.Count(node => node is not ContainerInfo));

        ContainerInfo folder2 = root.Children.OfType<ContainerInfo>().Single(c => c.Name == "Folder2");
        Assert.Equal(3, folder2.Children.Count);

        // Imbrication profonde : Folder2 > Folder2.1 > Folder2.1.1 > Connection2.1.1.1
        ContainerInfo folder21 = folder2.Children.OfType<ContainerInfo>().Single(c => c.Name == "Folder2.1");
        ContainerInfo folder211 = folder21.Children.OfType<ContainerInfo>().Single(c => c.Name == "Folder2.1.1");
        Assert.Contains(folder211.Children, c => c.Name == "Connection2.1.1.1");
        Assert.DoesNotContain(folder211.Children, c => c is ContainerInfo);

        // Folder2.2 contient un sous-dossier d'héritage + 4 connexions
        ContainerInfo folder22 = folder2.Children.OfType<ContainerInfo>().Single(c => c.Name == "Folder2.2");
        Assert.Equal(5, folder22.Children.Count);
        Assert.Contains(folder22.Children, c => c.Name == "Folder2.2.1 InheritAll");
    }

    [Fact]
    public void PlainV26_ConnectionPropertiesAreRead()
    {
        ConnectionTreeModel model = Deserialize(LoadFixture("confCons_v2_6.xml"));

        ConnectionInfo rootConnection = model.GetRecursiveChildList().Single(c => c.Name == "rootConnection");
        Assert.Equal(ProtocolType.RDP, rootConnection.Protocol);
        Assert.Equal(3389, rootConnection.Port);
        Assert.Equal("root", rootConnection.Username);

        ConnectionInfo sshConnection = model.GetRecursiveChildList().Single(c => c.Name == "Connection1.3");
        Assert.Equal(ProtocolType.SSH2, sshConnection.Protocol);
        Assert.Equal(22, sshConnection.Port);
    }

    [Fact]
    public void PlainV26_InheritanceFlagsAreRead()
    {
        ConnectionTreeModel model = Deserialize(LoadFixture("confCons_v2_6.xml"));

        ConnectionInfo inheriting = model.GetRecursiveChildList().Single(c => c.Name == "InheritalAllConnection");
        Assert.True(inheriting.Inheritance.Username);
        Assert.True(inheriting.Inheritance.Password);
        Assert.True(inheriting.Inheritance.Protocol);

        ConnectionInfo notInheriting = model.GetRecursiveChildList().Single(c => c.Name == "rootConnection");
        Assert.False(notInheriting.Inheritance.Username);
    }

    [Fact]
    public void Deserialize_MarksConnectionsFileAsLoaded()
    {
        Deserialize(LoadFixture("confCons_v2_6.xml"));
        Assert.True(Runtime.ConnectionsService.IsConnectionsFileLoaded);
    }

    // ----- Fichier v2.6 chiffré en fichier complet (mot de passe "Password") -----

    [Fact]
    public void EncryptedV26_WithCorrectPassword_ImportsStructure()
    {
        ConnectionTreeModel model = Deserialize(
            LoadFixture("confCons_v2_6_passwordis_Password_fullencryption.xml"), "Password");

        Assert.NotEmpty(model.RootNodes);
        Assert.Equal(3, model.RootNodes[0].Children.Count);

        ContainerInfo root = (ContainerInfo)model.RootNodes[0];
        Assert.Contains(root.Children, c => c.Name == "Folder1");
        Assert.Contains(root.Children, c => c.Name == "Folder2");
        Assert.Contains(root.Children, c => c.Name == "rootConnection");
    }

    [Fact]
    public void EncryptedV26_WithWrongPassword_ReturnsNull()
    {
        // L'authentification du fichier échoue : le désérialiseur renvoie null sans lever
        // d'exception (comportement amont conservé).
        ConnectionTreeModel model = Deserialize(
            LoadFixture("confCons_v2_6_passwordis_Password_fullencryption.xml"), "WrongPassword");
        Assert.Null(model);
    }

    // ----- Fichier legacy v2.5 -----

    [Fact]
    public void PlainV25_StillImports()
    {
        ConnectionTreeModel model = Deserialize(LoadFixture("confCons_v2_5.xml"));

        Assert.NotEmpty(model.RootNodes);
        Assert.NotEmpty(model.RootNodes[0].Children);
    }

    // ----- Aller-retour enregistrement → chargement -----

    private static string SaveLikeTheApp(RootNodeInfo root)
    {
        ConnectionTreeModel model = new();
        model.AddRootNode(root);
        return new XmlConnectionSerializerFactory()
            .Build(new AeadCryptographyProvider(), model)
            .Serialize(root);
    }

    private static RootNodeInfo BuildSampleTree(out ConnectionInfo connection)
    {
        RootNodeInfo root = new(RootNodeType.Connection);
        ContainerInfo folder = new() { Name = "folder", Color = "Blue" };
        connection = new ConnectionInfo
        {
            Name = "con1",
            Hostname = "server01",
            Username = "user1",
            Color = "Red"
        };
        ConnectionInfo inheriting = new ConnectionInfo { Name = "con2" };
        inheriting.Inheritance.Color = true;
        root.AddChild(folder);
        folder.AddChild(connection);
        folder.AddChild(inheriting);
        return root;
    }

    [Fact]
    public void RoundTrip_SavedFileVersionIsSupported()
    {
        RootNodeInfo root = BuildSampleTree(out _);
        string savedXml = SaveLikeTheApp(root);

        var document = SecureXmlHelper.LoadXmlFromString(savedXml);
        double savedVersion = double.Parse(document.DocumentElement.GetAttribute("ConfVersion"),
            CultureInfo.InvariantCulture);

        Assert.True(savedVersion <= XmlConnectionsDeserializer.MaxSupportedConfVersion,
            $"Version enregistrée {savedVersion} non supportée par le chargeur.");
    }

    [Fact]
    public void RoundTrip_SavedConnectionCanBeLoadedBack()
    {
        RootNodeInfo root = BuildSampleTree(out _);
        string savedXml = SaveLikeTheApp(root);

        ConnectionTreeModel loaded = Deserialize(savedXml, root.PasswordString);

        ConnectionInfo loadedConnection = loaded.GetRecursiveChildList().Single(c => c.Name == "con1");
        Assert.Equal("server01", loadedConnection.Hostname);
        Assert.Equal("user1", loadedConnection.Username);
        Assert.Equal("Red", loadedConnection.Color);

        ConnectionInfo loadedFolder = loaded.GetRecursiveChildList().Single(c => c.Name == "folder");
        Assert.Equal("Blue", loadedFolder.Color);

        // L'héritage de couleur doit suivre le dossier parent
        ConnectionInfo loadedInheriting = loaded.GetRecursiveChildList().Single(c => c.Name == "con2");
        Assert.True(loadedInheriting.Inheritance.Color);
        Assert.Equal("Blue", loadedInheriting.Color);
    }

    // ----- Héritage dossier -> connexions (lecture de valeur héritée) -----

    [Fact]
    public void InheritedPropertyValue_ResolvedFromParentOnRead()
    {
        // Dossier parent avec Password/Hostname ; enfant héritant Password.
        RootNodeInfo root = new(RootNodeType.Connection);
        ContainerInfo folder = new() { Name = "dossier", Username = "parent-user", Password = "parent-pass" };
        ConnectionInfo child = new() { Name = "enfant", Username = "propre", Password = "propre-pass" };
        child.Inheritance.Password = true;
        root.AddChild(folder);
        folder.AddChild(child);

        // Le flag d'héritage est actif : Parent valide + InheritanceActive
        Assert.True(child.Inheritance.InheritanceActive);
        Assert.Equal("parent-pass", child.Password);   // valeur héritée
        Assert.Equal("propre", child.Username);        // non héritée = valeur propre

        // Décocher l'héritage retombe sur la valeur propre
        child.Inheritance.Password = false;
        Assert.Equal("propre-pass", child.Password);
    }

    // ----- Panels & onglets : persistance de Panel / TabColor / Icon -----

    [Fact]
    public void PanelTabColorAndIcon_SurviveRoundTrip()
    {
        RootNodeInfo root = new(RootNodeType.Connection);
        ConnectionInfo con = new()
        {
            Name = "srv",
            Hostname = "h",
            Panel = "Administration",
            TabColor = "#FF8800",
            Icon = "Server"
        };
        root.AddChild(con);

        ConnectionTreeModel model = new();
        model.AddRootNode(root);
        string xml = new XmlConnectionSerializerFactory()
            .Build(new mRemoteNG.Security.SymmetricEncryption.AeadCryptographyProvider(), model)
            .Serialize(root);
        ConnectionTreeModel loaded = new XmlConnectionsDeserializer().Deserialize(xml);

        ConnectionInfo reloaded = loaded.GetRecursiveChildList().Single(c => c.Name == "srv");
        Assert.Equal("Administration", reloaded.Panel);
        Assert.Equal("#FF8800", reloaded.TabColor);
        Assert.Equal("Server", reloaded.Icon);
    }

}
