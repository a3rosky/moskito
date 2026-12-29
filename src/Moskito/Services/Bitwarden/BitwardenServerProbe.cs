namespace Moskito.Services.Bitwarden;

/// <summary>
/// Test d'atteignabilité du serveur du coffre tierce (Vaultwarden/Bitwarden
/// auto-hébergé) — isolé derrière une interface pour être simulé dans les tests.
/// </summary>
public interface IBitwardenServerProbe
{
    /// <summary>
    /// Vrai si le serveur répond HTTP (quel que soit le code de retour — une
    /// réponse 401/404 prouve que le serveur est joignable). Ne lève pas
    /// d'exception réseau : l'annulation par <paramref name="ct"/> reste propagée.
    /// </summary>
    Task<bool> IsReachableAsync(string serverUrl, CancellationToken ct = default);
}

/// <summary>
/// Sondage HTTP réel : une simple requête GET avec court délai (5 s). Toute
/// erreur réseau ou TLS est lue comme « injoignable », jamais comme un crash.
/// </summary>
public sealed class HttpBitwardenServerProbe : IBitwardenServerProbe
{
    private static readonly TimeSpan Timeout = TimeSpan.FromSeconds(5);

    public async Task<bool> IsReachableAsync(string serverUrl, CancellationToken ct = default)
    {
        if (string.IsNullOrWhiteSpace(serverUrl)) return false;

        try
        {
            using HttpClient http = new() { Timeout = Timeout };
            using HttpResponseMessage response = await http
                .GetAsync(serverUrl, HttpCompletionOption.ResponseHeadersRead, ct)
                .ConfigureAwait(false);
            return true;
        }
        catch (OperationCanceledException) when (!ct.IsCancellationRequested)
        {
            return false;   // délai de sondage dépassé
        }
        catch (Exception)
        {
            return false;   // réseau, DNS, TLS… : serveur injoignable
        }
    }
}
