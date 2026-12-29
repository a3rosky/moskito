using System.Globalization;
using System.Resources;
using mRemoteNG.Connection;
using Xunit;

namespace mRemoteNG.Core.Tests;

/// <summary>
/// Les libellés localisés des propriétés doivent résoudre en français : le noyau
/// embarque Language.fr.resx dans une assembly satellite dont le nom de ressource
/// doit correspondre exactement au nom neutre (piège récurrent du LogicalName).
/// </summary>
public class LanguageResourcesTests
{
    private static readonly ResourceManager Resources =
        new("mRemoteNG.Language.Language", typeof(ConnectionInfo).Assembly);

    [Fact]
    public void FrenchResources_ResolveForPropertyLabels()
    {
        Assert.Equal("Nom d'utilisateur", Resources.GetString("Username", new CultureInfo("fr")));
        Assert.Equal("Mot de passe", Resources.GetString("Password", new CultureInfo("fr")));
        Assert.Equal("Domaine", Resources.GetString("Domain", new CultureInfo("fr")));
        Assert.Equal("Nom", Resources.GetString("Name", new CultureInfo("fr")));
        Assert.Equal("Couleur", Resources.GetString("Color", new CultureInfo("fr")));
        Assert.Equal("Couleur de l'onglet", Resources.GetString("TabColor", new CultureInfo("fr")));
        Assert.Equal("Couleur du cadre", Resources.GetString("ConnectionFrameColor", new CultureInfo("fr")));
        Assert.Equal("Ouvrir en console", Resources.GetString("OpenInConsole", new CultureInfo("fr")));
    }

    [Fact]
    public void NeutralResources_StillAvailableInEnglish()
    {
        Assert.False(string.IsNullOrEmpty(Resources.GetString("Username", new CultureInfo("en"))));
    }
}
