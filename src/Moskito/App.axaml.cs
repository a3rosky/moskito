using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Markup.Xaml;
using Moskito.ViewModels;
using Moskito.Views;

namespace Moskito;

public partial class App : Application
{
    public override void Initialize()
    {
        AvaloniaXamlLoader.Load(this);
    }

    public override void OnFrameworkInitializationCompleted()
    {
        if (ApplicationLifetime is IClassicDesktopStyleApplicationLifetime desktop)
        {
            // Liste des icônes de connexions (dropdown de la grille de propriétés).
            ConnectionIconLoader.Load();

            // Options de l'application (thème, dispositions) puis fenêtre principale.
            AppOptions options = AppOptions.Current;
            options.ApplyTheme();

            MainViewModel mainViewModel = new()
            {
                IsQuickConnectVisible = options.ShowQuickConnect,
                IsConfigPanelVisible = options.ShowConfigPanel,
                IsConnectionsPanelVisible = options.ShowConnectionsPanel
            };

            // Synchronisation multi-machines (offline-first) : les changements
            // appliqués depuis un autre ordinateur sont rechargés en direct.
            Sync.SyncService.Instance.FileApplied += (_, e) =>
                Avalonia.Threading.Dispatcher.UIThread.Post(() =>
                {
                    try
                    {
                        if (e.Name.Contains("connection", StringComparison.OrdinalIgnoreCase))
                        {
                            mainViewModel.ReloadCommand.Execute(null);
                        }
                        else if (e.Name.Contains("option", StringComparison.OrdinalIgnoreCase))
                        {
                            AppOptions.Current.RestoreFrom(File.ReadAllText(e.FilePath));
                            AppOptions.Current.ApplyTheme();
                        }
                        // « vault » : remplacé sur disque — le coffre se rechargera
                        // au prochain déverrouillage (jamais de données perdues).
                    }
                    catch
                    {
                        // Rechargement best-effort : l'état local reste utilisable.
                    }
                });
            Sync.SyncService.Instance.Start();

            desktop.MainWindow = new MainWindow
            {
                DataContext = mainViewModel,
            };
        }

        base.OnFrameworkInitializationCompleted();
    }
}