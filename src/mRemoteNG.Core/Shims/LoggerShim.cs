// Shim Linux (Moskito) : remplace le Logger log4net upstream (Configuration WinForms/syslog).
// Écrit dans un simple fichier de logs via le message collector de l'UI plus tard.
using System;

namespace mRemoteNG.App
{
    public sealed class Logger
    {
        public static Logger Instance { get; } = new();

        public SimpleLog Log { get; } = new();

        private Logger()
        {
        }
    }

    public sealed class SimpleLog
    {
        public void Info(object message) => Write("INFO", message);
        public void Debug(object message) => Write("DEBUG", message);
        public void Warn(object message) => Write("WARN", message);
        public void Error(object message) => Write("ERROR", message);

        private static void Write(string level, object message)
        {
            Console.WriteLine($"{DateTime.Now:yyyy-MM-dd HH:mm:ss.fff} [{level}] {message}");
        }
    }
}
