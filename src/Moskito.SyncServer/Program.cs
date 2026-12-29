using Moskito.SyncServer;

// Serveur de synchro Moskito : petit daemon REST sans UI, stockage par blobs
// versionnés, authentification par jeton Bearer. Arrêt propre par Ctrl+C / SIGTERM.

SyncServerOptions options = SyncServerOptions.Parse(args);
WebApplication app = SyncServerHost.Build(options);

app.Logger.LogInformation("Serveur de synchro Moskito — données : {Data}, écoute : {Urls}",
    options.DataDirectory, options.Urls);
if (options.GeneratedToken)
{
    app.Logger.LogWarning("Aucun jeton configuré (MOSKITO_SYNC_TOKEN / --token) — jeton généré, à copier côté client : {Token}",
        options.Token);
}

await app.RunAsync();
