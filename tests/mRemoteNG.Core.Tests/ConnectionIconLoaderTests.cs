using mRemoteNG.Connection;
using Moskito;
using Xunit;

namespace mRemoteNG.Core.Tests;

/// <summary>Les icônes embarquées (Assets/Icons) doivent alimenter le dropdown Icon.</summary>
public class ConnectionIconLoaderTests
{
    [Fact]
    public void EmbeddedIcons_AreDiscovered()
    {
        ConnectionIcon.Icons = [];
        ConnectionIconLoader.Load();

        Assert.NotEmpty(ConnectionIcon.Icons);
        Assert.Contains("SSH", ConnectionIcon.Icons);
        Assert.Contains("Windows", ConnectionIcon.Icons);
        // Noms sans extension, triés
        Assert.DoesNotContain(ConnectionIcon.Icons, n => n.EndsWith(".ico"));
    }

    [Fact]
    public void IconProperty_StandardValuesExposedForDropdown()
    {
        ConnectionIcon.Icons = ["SSH", "Windows"];
        ConnectionInfo connection = new() { Name = "x", Hostname = "h" };

        var descriptor = System.ComponentModel.TypeDescriptor.GetProperties(connection)["Icon"];
        Assert.NotNull(descriptor);
        Assert.True(descriptor!.Converter.GetStandardValuesSupported());
        var values = descriptor.Converter.GetStandardValues();
        Assert.Contains("SSH", System.Linq.Enumerable.Cast<object>(values!).Select(v => v?.ToString()));
    }
}
