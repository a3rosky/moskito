namespace Moskito.Sync;

/// <summary>
/// Surveillance des fichiers locaux suivis par la synchro avec un debounce
/// (~1 s) : chaque écriture (locale ou appliquée depuis le distant) réveille le
/// moteur une fois le fichier stabilisé. Une seule notification par rafale.
/// </summary>
public sealed class FileChangeWatcher : IDisposable
{
    private readonly List<FileSystemWatcher> _watchers = [];
    private readonly HashSet<string> _fileNames;
    private readonly TimeSpan _debounce;
    private readonly Action _onChange;
    private readonly Timer _debounceTimer;

    /// <summary>Surveille un ou plusieurs répertoires contenant les fichiers nommés.</summary>
    public FileChangeWatcher(IEnumerable<string> directories, IEnumerable<string> fileNames, TimeSpan debounce, Action onChange)
    {
        _fileNames = new HashSet<string>(fileNames, StringComparer.OrdinalIgnoreCase);
        _debounce = debounce;
        _onChange = onChange;
        _debounceTimer = new Timer(Fire, null, Timeout.InfiniteTimeSpan, Timeout.InfiniteTimeSpan);

        foreach (string directory in directories.Distinct(StringComparer.OrdinalIgnoreCase))
        {
            if (!Directory.Exists(directory)) continue;
            FileSystemWatcher watcher = new(directory)
            {
                Filter = "*",
                NotifyFilter = NotifyFilters.LastWrite | NotifyFilters.FileName | NotifyFilters.Size
            };
            watcher.Changed += OnFileEvent;
            watcher.Created += OnFileEvent;
            watcher.Deleted += OnFileEvent;
            watcher.Renamed += OnFileEvent;
            watcher.EnableRaisingEvents = true;
            _watchers.Add(watcher);
        }
    }

    private void OnFileEvent(object sender, FileSystemEventArgs e)
    {
        if (e.Name == null || !_fileNames.Contains(e.Name)) return;
        // Redémarrage du timer : une seule notification ~1 s après la dernière écriture.
        _debounceTimer.Change(_debounce, Timeout.InfiniteTimeSpan);
    }

    private void Fire(object? _)
    {
        try { _onChange(); }
        catch { /* le moteur est réveillé par simple notification */ }
    }

    public void Dispose()
    {
        _debounceTimer.Dispose();
        foreach (FileSystemWatcher watcher in _watchers) watcher.Dispose();
        _watchers.Clear();
    }
}
