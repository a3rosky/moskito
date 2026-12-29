using System.Diagnostics;
using System.Text;

namespace Moskito.Services.Bitwarden;

/// <summary>Résultat brut d'une commande <c>bw</c> : code de sortie et sorties standard/erreur.</summary>
public sealed record BitwardenCliResult(int ExitCode, string StandardOutput, string StandardError);

/// <summary>
/// Exécution de la CLI <c>bw</c>, isolée derrière une interface : le service
/// coffre est testable sans vraie CLI (les tests scriptent les sorties) et
/// l'implémentation réelle reste un simple lancement de processus.
/// </summary>
public interface IBitwardenCliRunner
{
    /// <summary>
    /// Lance <paramref name="cliPath"/> avec <paramref name="args"/> (+ variables
    /// d'environnement éphémères) et retourne le résultat brut. Lève
    /// <see cref="BitwardenVaultException"/> (CliNotFound) si le processus ne peut
    /// pas démarrer. Le code de sortie non nul n'est <b>pas</b> une erreur ici :
    /// c'est l'appelant qui traduit la sortie d'erreur.
    /// </summary>
    Task<BitwardenCliResult> RunAsync(
        string cliPath,
        IReadOnlyList<string> args,
        IReadOnlyDictionary<string, string>? environment,
        CancellationToken ct);
}

/// <summary>Exécution réelle de <c>bw</c> : processus sans fenêtre, sorties UTF-8.</summary>
public sealed class ProcessBitwardenCliRunner : IBitwardenCliRunner
{
    public async Task<BitwardenCliResult> RunAsync(
        string cliPath,
        IReadOnlyList<string> args,
        IReadOnlyDictionary<string, string>? environment,
        CancellationToken ct)
    {
        ProcessStartInfo startInfo = new()
        {
            FileName = cliPath,
            UseShellExecute = false,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            CreateNoWindow = true,
            StandardOutputEncoding = Encoding.UTF8,
            StandardErrorEncoding = Encoding.UTF8
        };
        foreach (string arg in args) startInfo.ArgumentList.Add(arg);
        if (environment != null)
        {
            foreach ((string key, string value) in environment)
                startInfo.Environment[key] = value;
        }

        using Process process = new() { StartInfo = startInfo };
        try
        {
            process.Start();
        }
        catch (Exception ex)
        {
            throw new BitwardenVaultException(
                $"Impossible de lancer la CLI bw ({ex.Message}). {BitwardenVaultService.InstallHint}",
                BitwardenErrorReason.CliNotFound,
                ex);
        }

        Task<string> stdoutTask = process.StandardOutput.ReadToEndAsync(ct);
        Task<string> stderrTask = process.StandardError.ReadToEndAsync(ct);
        await process.WaitForExitAsync(ct).ConfigureAwait(false);
        string stdout = await stdoutTask.ConfigureAwait(false);
        string stderr = await stderrTask.ConfigureAwait(false);

        return new BitwardenCliResult(process.ExitCode, stdout, stderr);
    }
}
