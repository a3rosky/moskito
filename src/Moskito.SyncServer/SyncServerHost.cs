using System.Diagnostics;
using System.Security.Cryptography;
using System.Text;
using Microsoft.AspNetCore.Builder;
using Microsoft.AspNetCore.Http;
using Microsoft.Extensions.Logging;

namespace Moskito.SyncServer;

/// <summary>
/// Construction de l'application Minimal API du serveur de synchro Moskito.
/// API : GET /health, GET /api/blobs, GET /api/blobs/{name}, PUT /api/blobs/{name}.
/// Authentification par jeton Bearer sur /api/* ; le serveur ne voit que des
/// blobs déjà chiffrés côté client (le contenu lui est opaque).
/// </summary>
public static class SyncServerHost
{
    public static WebApplication Build(SyncServerOptions options)
    {
        WebApplicationBuilder builder = WebApplication.CreateBuilder();
        builder.WebHost.UseUrls(options.Urls);
        builder.Logging.ClearProviders();
        builder.Logging.AddSimpleConsole(console =>
        {
            console.SingleLine = true;
            console.TimestampFormat = "yyyy-MM-dd HH:mm:ss ";
        });
        // Journal minimal : le journal de requêtes intégré d'ASP.NET est remplacé
        // par une ligne par requête (middleware ci-dessous).
        builder.Logging.AddFilter("Microsoft.AspNetCore", LogLevel.Warning);

        WebApplication app = builder.Build();
        BlobStore store = new(options.DataDirectory);

        // Journal minimal : date, méthode, chemin, statut, durée.
        app.Use(async (context, next) =>
        {
            Stopwatch watch = Stopwatch.StartNew();
            await next();
            if (!options.Quiet)
            {
                app.Logger.LogInformation("{Date} {Method} {Path} -> {Status} ({Elapsed} ms)",
                    DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"), context.Request.Method,
                    context.Request.Path, context.Response.StatusCode, watch.ElapsedMilliseconds);
            }
        });

        // Authentification Bearer sur toute l'API (comparaison en temps constant).
        app.Use(async (context, next) =>
        {
            if (context.Request.Path.StartsWithSegments("/api"))
            {
                string provided = ExtractBearer(context.Request.Headers["Authorization"].ToString());
                if (!TokensEqual(provided, options.Token))
                {
                    context.Response.StatusCode = StatusCodes.Status401Unauthorized;
                    await context.Response.WriteAsync("Jeton Bearer manquant ou invalide.");
                    return;
                }
            }

            await next();
        });

        app.MapGet("/health", () => Results.Text("ok", "text/plain"));

        app.MapGet("/api/blobs", () => Results.Json(
            store.List().Select(b => new { name = b.Name, version = b.Version, updated = b.UpdatedUtc })));

        app.MapGet("/api/blobs/{name}", (HttpContext context, string name) =>
        {
            if (!BlobStore.IsValidName(name))
                return Results.BadRequest(new { error = "Nom de blob invalide." });

            BlobContent? blob = store.Read(name);
            if (blob == null) return Results.NotFound();

            context.Response.Headers.ETag = "\"" + blob.Info.Version + "\"";
            context.Response.Headers["X-Blob-Version"] = blob.Info.Version.ToString();
            context.Response.Headers["Last-Modified"] = blob.Info.UpdatedUtc.ToString("R");
            return Results.Bytes(blob.Content, "application/octet-stream");
        });

        app.MapPut("/api/blobs/{name}", async (HttpContext context, string name) =>
        {
            if (!BlobStore.IsValidName(name))
                return Results.BadRequest(new { error = "Nom de blob invalide." });

            byte[] body;
            using (MemoryStream buffer = new())
            {
                await context.Request.Body.CopyToAsync(buffer, context.RequestAborted);
                body = buffer.ToArray();
            }

            // If-Match : version attendue (0 = création), « * » = existence exigée.
            string ifMatch = context.Request.Headers.IfMatch.ToString();
            long? expected = null;
            if (!string.IsNullOrEmpty(ifMatch))
            {
                if (ifMatch.Trim() == "*")
                {
                    if (store.Info(name) == null)
                        return PreconditionFailed(name, 0);
                }
                else if (!long.TryParse(ifMatch.Trim().Trim('"'), out long version))
                {
                    return Results.BadRequest(new { error = "En-tête If-Match invalide." });
                }
                else
                {
                    expected = version;
                }
            }

            PutResult result = store.Put(name, body, expected);
            if (!result.Success)
                return PreconditionFailed(name, result.Current?.Version ?? 0);

            BlobInfo info = result.Current!;
            return Results.Json(new { name = info.Name, version = info.Version, updated = info.UpdatedUtc });
        });

        return app;
    }

    /// <summary>Réponse 412 avec la version courante (le client s'en sert pour réconcilier).</summary>
    private static IResult PreconditionFailed(string name, long currentVersion) =>
        Results.Json(new { name, version = currentVersion }, statusCode: StatusCodes.Status412PreconditionFailed);

    private static string ExtractBearer(string authorization)
    {
        return authorization.StartsWith("Bearer ", StringComparison.OrdinalIgnoreCase)
            ? authorization["Bearer ".Length..].Trim()
            : string.Empty;
    }

    /// <summary>Comparaison en temps constant (hashs SHA-256, longueurs égales).</summary>
    private static bool TokensEqual(string provided, string expected) =>
        CryptographicOperations.FixedTimeEquals(
            SHA256.HashData(Encoding.UTF8.GetBytes(provided)),
            SHA256.HashData(Encoding.UTF8.GetBytes(expected)));
}
