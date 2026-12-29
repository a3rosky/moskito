using System.Security.Cryptography;

namespace Moskito.SyncServer;

/// <summary>
/// Options du serveur de synchro : jeton Bearer, répertoire de données, URL
/// d'écoute. Configurables par arguments de ligne de commande ou variables
/// d'environnement — voir le README du projet.
/// </summary>
public sealed class SyncServerOptions
{
    /// <summary>Jeton Bearer exigé sur /api/* (comparaison en temps constant).</summary>
    public string Token { get; set; } = string.Empty;

    /// <summary>Répertoire de stockage des blobs (un fichier atomique par blob).</summary>
    public string DataDirectory { get; set; } = Path.Combine(Environment.CurrentDirectory, "data");

    /// <summary>URL d'écoute Kestrel (standard ASP.NET : --urls / ASPNETCORE_URLS).</summary>
    public string Urls { get; set; } = "http://127.0.0.1:5210";

    /// <summary>Vrai si le jeton a été généré faute de configuration (à afficher au démarrage).</summary>
    public bool GeneratedToken { get; private set; }

    /// <summary>Désactive le journal minimal des requêtes (utile pour les tests).</summary>
    public bool Quiet { get; set; }

    /// <summary>
    /// Analyse les arguments et l'environnement. Ordre de priorité pour le jeton :
    /// `--token` / `--token-file` / MOSKITO_SYNC_TOKEN, puis jeton aléatoire généré.
    /// </summary>
    public static SyncServerOptions Parse(string[] args)
    {
        SyncServerOptions options = new();

        // Environnement d'abord, les arguments l'emportent ensuite.
        string? envToken = Environment.GetEnvironmentVariable("MOSKITO_SYNC_TOKEN");
        if (!string.IsNullOrEmpty(envToken)) options.Token = envToken;
        string? envData = Environment.GetEnvironmentVariable("MOSKITO_SYNC_DATA");
        if (!string.IsNullOrEmpty(envData)) options.DataDirectory = envData;
        string? envUrls = Environment.GetEnvironmentVariable("ASPNETCORE_URLS");
        if (!string.IsNullOrEmpty(envUrls)) options.Urls = envUrls;

        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--token" when i + 1 < args.Length:
                    options.Token = args[++i];
                    break;
                case "--token-file" when i + 1 < args.Length:
                    options.Token = File.ReadAllText(args[++i]).Trim();
                    break;
                case "--data" when i + 1 < args.Length:
                    options.DataDirectory = args[++i];
                    break;
                case "--urls" when i + 1 < args.Length:
                    options.Urls = args[++i];
                    break;
                case "--quiet":
                    options.Quiet = true;
                    break;
            }
        }

        if (string.IsNullOrWhiteSpace(options.Token))
        {
            // Aucun jeton configuré : jeton aléatoire affiché une fois au démarrage,
            // à copier dans les clients. Le serveur ne démarre jamais sans jeton.
            options.Token = Convert.ToHexString(RandomNumberGenerator.GetBytes(32)).ToLowerInvariant();
            options.GeneratedToken = true;
        }

        return options;
    }
}
