using Moskito.Services.Bitwarden;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Logique des références « bw:&lt;id-ou-nom&gt; » portées par MoskitoCredential :
/// préfixage, analyse, reconnaissance d'identifiant et choix d'un item par nom.
/// Pur, sans appel réseau ni processus.
/// </summary>
public class BitwardenReferenceTests
{
    private static BitwardenListItem Item(string id, string name) =>
        new(id, name, "user-demo", "https://demo.example", "Exemples");

    [Theory]
    [InlineData("bw:00000000-0000-4000-8000-000000000001", true)]
    [InlineData("BW:SSH local", true)]
    [InlineData("  bw:SSH local  ", true)]
    [InlineData("ssh://user-demo@demo.example", false)]
    [InlineData("SSH local", false)]
    [InlineData("", false)]
    [InlineData(null, false)]
    public void IsReference_DetectsPrefix(string value, bool expected)
    {
        Assert.Equal(expected, BitwardenReference.IsReference(value));
    }

    [Theory]
    [InlineData("bw:00000000-0000-4000-8000-000000000001", "00000000-0000-4000-8000-000000000001")]
    [InlineData("BW:SSH local", "SSH local")]
    [InlineData("  bw: SSH local ", "SSH local")]
    public void TryParse_ExtractsTarget(string value, string expected)
    {
        Assert.True(BitwardenReference.TryParse(value, out string target));
        Assert.Equal(expected, target);
    }

    [Theory]
    [InlineData("bw:")]
    [InlineData("bw:   ")]
    [InlineData("SSH local")]
    [InlineData("")]
    [InlineData(null)]
    public void TryParse_RejectsNonReferences(string value)
    {
        Assert.False(BitwardenReference.TryParse(value, out string target));
        Assert.Equal(string.Empty, target);
    }

    [Fact]
    public void Format_PrefixesStoredReference()
    {
        Assert.Equal("bw:00000000-0000-4000-8000-000000000001",
            BitwardenReference.Format("00000000-0000-4000-8000-000000000001"));
    }

    [Theory]
    [InlineData("00000000-0000-4000-8000-000000000001", true)]   // GUID
    [InlineData("00000000000040008000000000000001", true)]      // GUID sans tirets
    [InlineData("SSH local", false)]
    [InlineData("web-locale", false)]
    [InlineData("", false)]
    public void LooksLikeItemId_DistinguishesIdsFromNames(string target, bool expected)
    {
        Assert.Equal(expected, BitwardenReference.LooksLikeItemId(target));
    }

    [Fact]
    public void SelectByName_PrefersExactNameMatch()
    {
        BitwardenListItem[] candidates =
        [
            Item("00000000-0000-4000-8000-000000000001", "SSH local"),
            Item("00000000-0000-4000-8000-000000000002", "SSH local secondaire")
        ];

        BitwardenListItem pick = BitwardenReference.SelectByName(candidates, "ssh local");

        Assert.Equal("00000000-0000-4000-8000-000000000001", pick.Id);
    }

    [Fact]
    public void SelectByName_MultipleExactMatches_ThrowsAmbiguousItem()
    {
        BitwardenListItem[] candidates =
        [
            Item("00000000-0000-4000-8000-000000000001", "SSH local"),
            Item("00000000-0000-4000-8000-000000000002", "ssh local")
        ];

        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenReference.SelectByName(candidates, "SSH local"));
        Assert.Equal(BitwardenErrorReason.AmbiguousItem, ex.Reason);
    }

    [Fact]
    public void SelectByName_SingleCandidateWithoutExactMatch_UsesIt()
    {
        BitwardenListItem[] candidates =
        [
            Item("00000000-0000-4000-8000-000000000001", "SSH local secondaire")
        ];

        BitwardenListItem pick = BitwardenReference.SelectByName(candidates, "SSH");

        Assert.Equal("00000000-0000-4000-8000-000000000001", pick.Id);
    }

    [Fact]
    public void SelectByName_SeveralCandidatesWithoutExactMatch_ThrowsAmbiguousItem()
    {
        BitwardenListItem[] candidates =
        [
            Item("00000000-0000-4000-8000-000000000001", "SSH local"),
            Item("00000000-0000-4000-8000-000000000002", "SSH distant")
        ];

        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenReference.SelectByName(candidates, "SSH"));
        Assert.Equal(BitwardenErrorReason.AmbiguousItem, ex.Reason);
    }

    [Fact]
    public void SelectByName_NoCandidate_ThrowsItemNotFound()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenReference.SelectByName([], "SSH local"));
        Assert.Equal(BitwardenErrorReason.ItemNotFound, ex.Reason);
    }

    [Fact]
    public void SelectByName_EmptyName_ThrowsItemNotFound()
    {
        BitwardenVaultException ex = Assert.Throws<BitwardenVaultException>(
            () => BitwardenReference.SelectByName([Item("00000000-0000-4000-8000-000000000001", "SSH local")], " "));
        Assert.Equal(BitwardenErrorReason.ItemNotFound, ex.Reason);
    }
}
