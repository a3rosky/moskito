using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Analyse des sorties JSON de la CLI bw (status, list, get) sur des fixtures
/// fictives façon « sortie réelle » — identifiants de démonstration uniquement
/// (user-demo, demo.example, MONDOMAINE). Aucun appel réseau ni processus.
/// </summary>
public class BitwardenOutputParserTests
{
    private static string Fixture(string name) =>
        File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "Fixtures", name));

    [Theory]
    [InlineData("bw-status-unlocked.json", BitwardenVaultState.Unlocked)]
    [InlineData("bw-status-locked.json", BitwardenVaultState.Locked)]
    [InlineData("bw-status-unauthenticated.json", BitwardenVaultState.NotLoggedIn)]
    public void ParseStatus_MapsVaultStates(string fixture, BitwardenVaultState expected)
    {
        Assert.Equal(expected, BitwardenOutputParser.ParseStatus(Fixture(fixture)));
    }

    [Fact]
    public void ParseStatus_UnknownStatus_ThrowsParseError()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenOutputParser.ParseStatus("{\"status\":\"inconnu\"}"));
        Assert.Equal(BitwardenErrorReason.ParseError, ex.Reason);
    }

    [Fact]
    public void ParseStatus_MissingStatus_ThrowsParseError()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenOutputParser.ParseStatus("{\"serverUrl\":\"https://coffre.demo.example\"}"));
        Assert.Equal(BitwardenErrorReason.ParseError, ex.Reason);
    }

    [Fact]
    public void ParseStatus_InvalidJson_ThrowsParseError()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenOutputParser.ParseStatus("ceci n'est pas du json"));
        Assert.Equal(BitwardenErrorReason.ParseError, ex.Reason);
    }

    [Fact]
    public void ParseItems_MapsLoginItemsAndSkipsSecureNotes()
    {
        IReadOnlyList<BitwardenListItem> items = BitwardenOutputParser.ParseItems(Fixture("bw-list-items.json"));

        // 4 items dans la fixture, dont une note sécurisée sans objet « login ».
        Assert.Equal(3, items.Count);
        Assert.DoesNotContain(items, item => item.Name == "Note de démonstration");

        BitwardenListItem ssh = items[0];
        Assert.Equal("00000000-0000-4000-8000-000000000001", ssh.Id);
        Assert.Equal("SSH local", ssh.Name);
        Assert.Equal("user-demo", ssh.Username);
        Assert.Equal("ssh://127.0.0.1", ssh.Uri);
        Assert.Equal(string.Empty, ssh.Folder);   // sans table de dossiers

        BitwardenListItem rdp = items[1];
        Assert.Equal("RDP local", rdp.Name);
        Assert.Equal("rdp://192.0.2.10", rdp.Uri);
        Assert.Equal(string.Empty, rdp.Folder);   // folderId null
    }

    [Fact]
    public void ParseItems_WithFolders_ResolvesFolderNames()
    {
        IReadOnlyDictionary<string, string> folders =
            BitwardenOutputParser.ParseFolders(Fixture("bw-list-folders.json"));
        IReadOnlyList<BitwardenListItem> items =
            BitwardenOutputParser.ParseItems(Fixture("bw-list-items.json"), folders);

        Assert.Equal("Exemples", items[0].Folder);
        Assert.Equal(string.Empty, items[1].Folder);
        Assert.Equal("Démonstration", items[2].Folder);
    }

    [Fact]
    public void ParseItems_EmptyList_ReturnsNoItem()
    {
        Assert.Empty(BitwardenOutputParser.ParseItems("[]"));
    }

    [Fact]
    public void ParseFolders_MapsIdsToNames()
    {
        IReadOnlyDictionary<string, string> folders =
            BitwardenOutputParser.ParseFolders(Fixture("bw-list-folders.json"));

        Assert.Equal(2, folders.Count);
        Assert.Equal("Exemples", folders["00000000-0000-4000-8000-0000000000f1"]);
        Assert.Equal("Démonstration", folders["00000000-0000-4000-8000-0000000000f2"]);
    }

    [Fact]
    public void ParseItem_ExtractsUsernamePasswordDomainUriAndTotp()
    {
        BitwardenItemDetail detail = BitwardenOutputParser.ParseItem(Fixture("bw-get-item.json"));

        Assert.Equal("00000000-0000-4000-8000-000000000001", detail.Id);
        Assert.Equal("SSH local", detail.Name);
        Assert.Equal("user-demo", detail.Username);
        Assert.Equal("D3mo-P@ss", detail.Password);
        Assert.Equal("MONDOMAINE", detail.Domain);   // champ personnalisé « domain »
        Assert.Equal("ssh://127.0.0.1", detail.Uri);
        Assert.Equal("JBSWY3DPEHPK3PXP", detail.Totp);
    }

    [Fact]
    public void ParseItem_WithoutDomainField_LeavesDomainEmpty()
    {
        const string json = """
        {
          "id": "00000000-0000-4000-8000-000000000002",
          "name": "RDP local",
          "fields": [ { "name": "commentaire", "value": "sans domaine", "type": 0 } ],
          "login": {
            "uris": [ { "match": null, "uri": "rdp://192.0.2.10" } ],
            "username": "user-demo",
            "password": "D3mo-P@ss!",
            "totp": null
          }
        }
        """;

        BitwardenItemDetail detail = BitwardenOutputParser.ParseItem(json);

        Assert.Equal(string.Empty, detail.Domain);   // jamais deviné depuis l'URI
        Assert.Equal("rdp://192.0.2.10", detail.Uri);
        Assert.Equal(string.Empty, detail.Totp);     // totp null
    }

    [Fact]
    public void ParseItem_DomainFieldMatchIsCaseInsensitive()
    {
        const string json = """
        {
          "id": "00000000-0000-4000-8000-000000000002",
          "name": "RDP local",
          "fields": [ { "name": "Domain", "value": "MONDOMAINE", "type": 1 } ],
          "login": { "username": "user-demo", "password": "D3mo-P@ss!" }
        }
        """;

        Assert.Equal("MONDOMAINE", BitwardenOutputParser.ParseItem(json).Domain);
    }

    [Fact]
    public void ParseItem_NonLoginItem_ThrowsParseError()
    {
        const string json = """
        {
          "id": "00000000-0000-4000-8000-000000000003",
          "name": "Note de démonstration",
          "type": 2,
          "secureNote": { "type": 0 }
        }
        """;

        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenOutputParser.ParseItem(json));
        Assert.Equal(BitwardenErrorReason.ParseError, ex.Reason);
    }

    [Fact]
    public void ParseItem_InvalidJson_ThrowsParseError()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenOutputParser.ParseItem("{"));
        Assert.Equal(BitwardenErrorReason.ParseError, ex.Reason);
    }
}
