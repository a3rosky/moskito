using System.IO;
using System.Linq;
using mRemoteNG.Config.Serializers;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using mRemoteNG.Tree;
using mRemoteNG.Tree.Root;
using Xunit;

namespace mRemoteNG.Core.Tests;

/// <summary>
/// Import CSV de gestionnaire de connexions (format Remote Desktop Manager /
/// mRemoteNG) : dossiers imbriqués via « Groupe\Sous-groupe », protocoles,
/// identifiants et domaine, URL web, valeurs par défaut.
/// </summary>
public class CsvConnectionsImporterTests
{
    private static string LoadFixture(string fileName) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", fileName));

    private static ContainerInfo Root(ConnectionTreeModel model) =>
        (ContainerInfo)model.RootNodes.OfType<RootNodeInfo>().First();

    private static ContainerInfo Folder(ContainerInfo parent, string name) =>
        parent.Children.OfType<ContainerInfo>().Single(c => c.Name == name);

    [Fact]
    public void Import_CreatesNestedFoldersFromGroupPath()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo root = Root(model);

        ContainerInfo clients = Folder(root, "Clients");
        ContainerInfo alpha = Folder(clients, "Alpha");
        Assert.Contains(alpha.Children.OfType<ContainerInfo>(), c => c.Name == "Ancien");
    }

    [Fact]
    public void Import_FolderRowsBecomeFoldersWithCredentials()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo root = Root(model);

        ContainerInfo clients = Folder(root, "Clients");
        Assert.Equal("demo.example", clients.Domain);

        // La ligne « Dossier » d'Alpha existe déjà via le groupe de ses connexions :
        // aucune duplication.
        ContainerInfo alpha = Folder(clients, "Alpha");
        Assert.Equal(1, clients.Children.OfType<ContainerInfo>().Count(c => c.Name == "Alpha"));
        Assert.NotNull(alpha);
    }

    [Fact]
    public void Import_MapsRdpConnectionWithDomainAndCredentials()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo alpha = Folder(Folder(Root(model), "Clients"), "Alpha");

        ConnectionInfo srvApp = alpha.Children.OfType<ConnectionInfo>().Single(c => c.Name == "SRV-APP");
        Assert.Equal(ProtocolType.RDP, srvApp.Protocol);
        Assert.Equal("10.0.0.12", srvApp.Hostname);
        Assert.Equal(3389, srvApp.Port);
        Assert.Equal("user-demo", srvApp.Username);
        Assert.Equal("demo.example", srvApp.Domain);
        Assert.Equal("D3mo-P@ss!", srvApp.Password);
        Assert.Equal("Bureau de l'application", srvApp.Description);
    }

    [Fact]
    public void Import_MapsSshShellToSsh2()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo beta = Folder(Folder(Root(model), "Clients"), "Beta");

        ConnectionInfo web = beta.Children.OfType<ConnectionInfo>().Single(c => c.Name == "LNX-WEB");
        Assert.Equal(ProtocolType.SSH2, web.Protocol);
        Assert.Equal(22, web.Port);
    }

    [Fact]
    public void Import_WebRowFallsBackToWebUrl()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo beta = Folder(Folder(Root(model), "Clients"), "Beta");

        ConnectionInfo idrac = beta.Children.OfType<ConnectionInfo>().Single(c => c.Name == "Console iDRAC");
        Assert.Equal(ProtocolType.HTTP, idrac.Protocol);
        Assert.Equal("https://10.0.2.30", idrac.Hostname);
        Assert.Equal("Carte de gestion, iDRAC 7", idrac.Description); // virgule entre guillemets
    }

    [Fact]
    public void Import_EmptyPortUsesProtocolDefault()
    {
        ConnectionTreeModel model = new CsvConnectionsImporter().Import(LoadFixture("entries_sample.csv"));
        ContainerInfo reseau = Folder(Root(model), "Réseau");

        ConnectionInfo sw = reseau.Children.OfType<ConnectionInfo>().Single(c => c.Name == "SW-CORE");
        Assert.Equal(ProtocolType.Telnet, sw.Protocol);
        Assert.Equal(23, sw.Port);

        ContainerInfo ancien = Folder(Folder(Folder(Root(model), "Clients"), "Alpha"), "Ancien");
        ConnectionInfo old = ancien.Children.OfType<ConnectionInfo>().Single(c => c.Name == "SRV-OLD");
        Assert.Equal(3389, old.Port); // port vide → défaut RDP
    }

    [Fact]
    public void Import_CountsRowsAndConnections()
    {
        CsvConnectionsImporter.ImportResult result =
            new CsvConnectionsImporter().ImportInto(new ContainerInfo(), LoadFixture("entries_sample.csv"));

        Assert.Equal(9, result.RowCount);
        Assert.Equal(7, result.ConnectionCount);
        Assert.Equal(5, result.FolderCount); // Clients, Alpha, Ancien, Beta, Réseau
    }

    [Fact]
    public void ParseCsv_SupportsQuotedFieldsAndEscapedQuotes()
    {
        var rows = CsvConnectionsImporter.ParseCsv(
            "Name,Description\n\"Nom, avec virgule\",\"Il disait \"\"bonjour\"\"\"\n");

        Assert.Single(rows);
        Assert.Equal("Nom, avec virgule", rows[0]["Name"]);
        Assert.Equal("Il disait \"bonjour\"", rows[0]["Description"]);
    }

    [Fact]
    public void ParseCsv_HandlesCrLfAndBom()
    {
        var rows = CsvConnectionsImporter.ParseCsv("\uFEFFName,Host\r\nsrv1,10.0.0.1\r\nsrv2,10.0.0.2\r\n");

        Assert.Equal(2, rows.Count);
        Assert.Equal("srv1", rows[0]["Name"]);
        Assert.Equal("10.0.0.2", rows[1]["Host"]);
    }

    [Fact]
    public void Import_UnknownProtocolFallsBackToRdpWithWarning()
    {
        CsvConnectionsImporter.ImportResult result = new CsvConnectionsImporter().ImportInto(
            new ContainerInfo(), "ConnectionType,Name,Host\nTéléporteur quantique,QT-1,10.9.9.9\n");

        Assert.Equal(1, result.ConnectionCount);
        Assert.NotEmpty(result.Warnings);
    }

    /// <summary>
    /// Validation sur un export réel (Remote Desktop Manager / RustConn) fourni par
    /// variable d'environnement MOSKITO_TEST_CSV — ignoré sinon (aucun identifiant
    /// réel n'est commité dans le dépôt).
    /// </summary>
    [Fact]
    public void ImportRealExport_WhenProvided()
    {
        string? path = System.Environment.GetEnvironmentVariable("MOSKITO_TEST_CSV");
        if (string.IsNullOrEmpty(path) || !File.Exists(path)) return;

        string csv = CsvConnectionsImporter.ReadFileText(path);
        CsvConnectionsImporter.ImportResult result =
            new CsvConnectionsImporter().ImportInto(new ContainerInfo(), csv);

        Assert.True(result.ConnectionCount > 0, "aucune connexion importée");
        Assert.True(result.FolderCount > 0, "aucun dossier importé");
        Assert.True(result.RowCount >= result.ConnectionCount, "plus de connexions que de lignes");
    }
}
