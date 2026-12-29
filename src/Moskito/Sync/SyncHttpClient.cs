using System.Net;
using System.Net.Http.Json;
using System.Text.Json;

namespace Moskito.Sync;

/// <summary>
/// Client HTTP du serveur de synchro Moskito (REST + jeton Bearer). Implémente
/// <see cref="ISyncTransport"/> : liste des versions, lecture, écriture
/// conditionnelle (If-Match) avec <see cref="SyncConflictException"/> en cas de
/// version obsolète.
/// </summary>
public sealed class SyncHttpClient : ISyncTransport, IDisposable
{
    private readonly HttpClient _http;

    private sealed record BlobDto(string Name, long Version, DateTime Updated);

    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true
    };

    public SyncHttpClient(Uri baseAddress, string token, TimeSpan? timeout = null)
    {
        _http = new HttpClient
        {
            BaseAddress = baseAddress,
            Timeout = timeout ?? TimeSpan.FromSeconds(10)
        };
        if (!string.IsNullOrEmpty(token))
            _http.DefaultRequestHeaders.Authorization = new("Bearer", token);
    }

    public async Task<IReadOnlyDictionary<string, RemoteBlobInfo>> ListAsync(CancellationToken ct = default)
    {
        List<BlobDto>? list = await _http.GetFromJsonAsync<List<BlobDto>>("api/blobs", JsonOptions, ct)
            ?? throw new HttpRequestException("Réponse illisible du serveur de synchro.");
        return list.ToDictionary(
            b => b.Name,
            b => new RemoteBlobInfo(b.Name, b.Version, b.Updated),
            StringComparer.Ordinal);
    }

    public async Task<RemoteBlobContent?> GetAsync(string name, CancellationToken ct = default)
    {
        using HttpResponseMessage response = await _http.GetAsync("api/blobs/" + name, ct);
        if (response.StatusCode == HttpStatusCode.NotFound) return null;
        response.EnsureSuccessStatusCode();

        byte[] content = await response.Content.ReadAsByteArrayAsync(ct);
        long version = ParseVersion(response);
        return new RemoteBlobContent(new RemoteBlobInfo(name, version, response.Content.Headers.LastModified?.UtcDateTime ?? DateTime.UtcNow), content);
    }

    public async Task<RemoteBlobInfo> PutAsync(string name, byte[] content, long ifMatch, CancellationToken ct = default)
    {
        using HttpRequestMessage request = new(HttpMethod.Put, "api/blobs/" + name)
        {
            Content = new ByteArrayContent(content)
        };
        request.Headers.TryAddWithoutValidation("If-Match", ifMatch.ToString());

        using HttpResponseMessage response = await _http.SendAsync(request, ct);
        if (response.StatusCode == HttpStatusCode.PreconditionFailed)
        {
            // Le corps porte la version courante pour réconcilier sans appel supplémentaire.
            long current = 0;
            try
            {
                BlobDto? dto = await response.Content.ReadFromJsonAsync<BlobDto>(JsonOptions, ct);
                current = dto?.Version ?? 0;
            }
            catch (JsonException)
            {
                // Corps illisible : la version reste inconnue (0).
            }

            throw new SyncConflictException($"Version distante « {name} » obsolète (courante : {current}).", current);
        }

        response.EnsureSuccessStatusCode();
        BlobDto? created = await response.Content.ReadFromJsonAsync<BlobDto>(JsonOptions, ct)
            ?? throw new HttpRequestException("Réponse illisible du serveur de synchro.");
        return new RemoteBlobInfo(created.Name, created.Version, created.Updated);
    }

    private static long ParseVersion(HttpResponseMessage response)
    {
        if (response.Headers.TryGetValues("X-Blob-Version", out IEnumerable<string>? values) &&
            long.TryParse(values.FirstOrDefault(), out long version))
        {
            return version;
        }

        return 0;
    }

    public void Dispose() => _http.Dispose();
}
