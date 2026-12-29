using System.Net;
using System.Net.Http.Headers;
using System.Text.Json;
using Microsoft.AspNetCore.Builder;
using Xunit;

namespace Moskito.SyncServer.Tests;

/// <summary>
/// Serveur de synchro (API REST) : authentification Bearer, métadonnées, lecture
/// avec version/ETag, écriture conditionnelle If-Match (détection de conflit).
/// Le serveur est démarré sur un port aléatoire de 127.0.0.1 (aucune UI).
/// </summary>
public class SyncServerHttpTests : IAsyncLifetime
{
    private string _testDir;
    private WebApplication _app;
    private HttpClient _client;

    public async Task InitializeAsync()
    {
        _testDir = Path.Combine(Path.GetTempPath(), "moskito-syncsrv-" + Guid.NewGuid().ToString("N"));
        SyncServerOptions options = new()
        {
            Token = "jeton-demo",
            DataDirectory = _testDir,
            Urls = "http://127.0.0.1:0",
            Quiet = true
        };

        _app = SyncServerHost.Build(options);
        await _app.StartAsync();

        _client = new HttpClient { BaseAddress = new Uri(_app.Urls.First()) };
        _client.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", "jeton-demo");
    }

    public async Task DisposeAsync()
    {
        _client.Dispose();
        await _app.StopAsync();
        await _app.DisposeAsync();
        try { Directory.Delete(_testDir, true); } catch { /* temp */ }
    }

    private static HttpRequestMessage PutRequest(string name, string body, string ifMatch)
    {
        HttpRequestMessage request = new(HttpMethod.Put, "api/blobs/" + name)
        {
            Content = new StringContent(body)
        };
        request.Headers.TryAddWithoutValidation("If-Match", ifMatch);
        return request;
    }

    [Fact]
    public async Task Health_SansJeton_Renvoie200()
    {
        using HttpClient anonymous = new() { BaseAddress = _client.BaseAddress };
        HttpResponseMessage response = await anonymous.GetAsync("/health");
        Assert.Equal(HttpStatusCode.OK, response.StatusCode);
    }

    [Fact]
    public async Task Api_SansJeton_Renvoie401()
    {
        using HttpClient anonymous = new() { BaseAddress = _client.BaseAddress };
        HttpResponseMessage response = await anonymous.GetAsync("/api/blobs");
        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
    }

    [Fact]
    public async Task Api_MauvaisJeton_Renvoie401()
    {
        using HttpClient faussaire = new() { BaseAddress = _client.BaseAddress };
        faussaire.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Bearer", "faux-jeton");
        HttpResponseMessage response = await faussaire.GetAsync("/api/blobs");
        Assert.Equal(HttpStatusCode.Unauthorized, response.StatusCode);
    }

    [Fact]
    public async Task Put_CreationPuisGet_RetourneContenuEtVersion()
    {
        HttpResponseMessage created = await _client.SendAsync(PutRequest("connections", "contenu-v1", "0"));
        Assert.Equal(HttpStatusCode.OK, created.StatusCode);

        JsonDocument meta = JsonDocument.Parse(await created.Content.ReadAsStringAsync());
        Assert.Equal(1, meta.RootElement.GetProperty("version").GetInt64());

        HttpResponseMessage got = await _client.GetAsync("/api/blobs/connections");
        Assert.Equal(HttpStatusCode.OK, got.StatusCode);
        Assert.Equal("contenu-v1", await got.Content.ReadAsStringAsync());
        Assert.Equal("1", got.Headers.GetValues("X-Blob-Version").First());
        Assert.Equal("\"1\"", got.Headers.ETag?.Tag);
    }

    [Fact]
    public async Task Put_IfMatchObsolete_Renvoie412AvecLaVersionCourante()
    {
        await _client.SendAsync(PutRequest("vault", "v1", "0"));
        HttpResponseMessage ok = await _client.SendAsync(PutRequest("vault", "v2", "1"));
        Assert.Equal(HttpStatusCode.OK, ok.StatusCode);

        HttpResponseMessage conflict = await _client.SendAsync(PutRequest("vault", "v3", "1"));
        Assert.Equal(HttpStatusCode.PreconditionFailed, conflict.StatusCode);

        JsonDocument body = JsonDocument.Parse(await conflict.Content.ReadAsStringAsync());
        Assert.Equal(2, body.RootElement.GetProperty("version").GetInt64());

        // La version obsolète n'a pas été appliquée.
        Assert.Equal("v2", await _client.GetStringAsync("/api/blobs/vault"));
    }

    [Fact]
    public async Task Put_CreationDeuxFois_Renvoie412()
    {
        await _client.SendAsync(PutRequest("options", "v1", "0"));
        HttpResponseMessage doublon = await _client.SendAsync(PutRequest("options", "v2", "0"));

        Assert.Equal(HttpStatusCode.PreconditionFailed, doublon.StatusCode);
        JsonDocument body = JsonDocument.Parse(await doublon.Content.ReadAsStringAsync());
        Assert.Equal(1, body.RootElement.GetProperty("version").GetInt64());
    }

    [Fact]
    public async Task Put_IfMatchEtoile_ExigeLeBlob()
    {
        HttpResponseMessage absent = await _client.SendAsync(PutRequest("vault", "v1", "*"));
        Assert.Equal(HttpStatusCode.PreconditionFailed, absent.StatusCode);

        await _client.SendAsync(PutRequest("vault", "v1", "0"));
        HttpResponseMessage present = await _client.SendAsync(PutRequest("vault", "v2", "*"));
        Assert.Equal(HttpStatusCode.OK, present.StatusCode);
    }

    [Fact]
    public async Task Get_BlobInconnu_Renvoie404()
    {
        HttpResponseMessage response = await _client.GetAsync("/api/blobs/jamais-cree");
        Assert.Equal(HttpStatusCode.NotFound, response.StatusCode);
    }

    [Fact]
    public async Task NomInvalide_Renvoie400()
    {
        HttpResponseMessage response = await _client.SendAsync(PutRequest("NomInvalide", "v1", "0"));
        Assert.Equal(HttpStatusCode.BadRequest, response.StatusCode);
    }

    [Fact]
    public async Task List_RetourneLesMetadonnees()
    {
        await _client.SendAsync(PutRequest("connections", "a", "0"));
        await _client.SendAsync(PutRequest("vault", "b", "0"));

        JsonDocument list = JsonDocument.Parse(await _client.GetStringAsync("/api/blobs"));
        JsonElement[] blobs = list.RootElement.EnumerateArray().ToArray();

        Assert.Equal(2, blobs.Length);
        Assert.Contains(blobs, b => b.GetProperty("name").GetString() == "connections" && b.GetProperty("version").GetInt64() == 1);
        Assert.Contains(blobs, b => b.GetProperty("name").GetString() == "vault" && b.GetProperty("version").GetInt64() == 1);
    }
}
