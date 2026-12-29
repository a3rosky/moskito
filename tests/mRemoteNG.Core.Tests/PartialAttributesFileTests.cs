using mRemoteNG.Config.Serializers.ConnectionSerializers.Xml;
using mRemoteNG.Tree;
using Xunit;
using Xunit.Abstractions;

namespace mRemoteNG.Core.Tests;

public class PartialAttributesFileTests(ITestOutputHelper output)
{
    [Fact]
    public void DeserializeSampleFile()
    {
        string path = Path.Combine(AppContext.BaseDirectory, "Fixtures", "confCons_sample.xml");
        output.WriteLine("lecture…");
        string xml = File.ReadAllText(path);
        output.WriteLine($"lu {xml.Length} caractères, désérialisation…");
        ConnectionTreeModel model = new XmlConnectionsDeserializer().Deserialize(xml);
        Assert.NotNull(model);
        int count = model.GetRecursiveChildList().Count();
        output.WriteLine($"OK : {count} nœuds");
        Assert.True(count >= 4);
    }
}
