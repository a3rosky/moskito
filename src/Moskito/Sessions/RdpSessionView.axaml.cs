using System.ComponentModel;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Platform;
using Avalonia.Threading;
using Moskito.Sessions;

namespace Moskito.Sessions;

/// <summary>
/// Héberge la session RDP : crée/pilote une fenêtre X11 enfant dans la fenêtre
/// Moskito pour y accueillir FreeRDP (/parent-window), redimensionnée avec l'onglet.
/// </summary>
public partial class RdpSessionView : UserControl
{
    private bool _attached;
    private bool _updating;

    public RdpSessionView()
    {
        InitializeComponent();

        AttachedToVisualTree += (_, _) =>
        {
            _attached = true;
            if (ViewModel is { } vm)
            {
                vm.PropertyChanged -= OnViewModelPropertyChanged;
                vm.PropertyChanged += OnViewModelPropertyChanged;
            }
            // Différé au prochain cycle de mise en page : les dimensions ne sont
            // disponibles qu'après la première mesure (0x0 au moment de l'attach).
            Dispatcher.UIThread.Post(() => AttachOrMoveViewport(), DispatcherPriority.Loaded);
        };

        DetachedFromVisualTree += (_, _) =>
        {
            _attached = false;
            ViewModel?.HideViewport();
        };

        // Chaque changement de taille réel de la zone de rendu repositionne la fenêtre.
        RenderArea.SizeChanged += (_, _) => AttachOrMoveViewport();

        // Le journal défile automatiquement en fin de session (erreurs visibles sans scroll).
        DataContextChanged += (_, _) =>
        {
            if (DataContext is ExternalSessionViewModel vm)
            {
                vm.Log.CollectionChanged += (_, _) =>
                    Dispatcher.UIThread.Post(() => LogScroller?.ScrollToEnd());
            }
        };
    }

    private RdpSessionViewModel? ViewModel => DataContext as RdpSessionViewModel;

    private void OnViewModelPropertyChanged(object? sender, PropertyChangedEventArgs e)
    {
        // Fin de session : la fenêtre native est cachée pour laisser voir le journal.
        if (e.PropertyName == nameof(ExternalSessionViewModel.IsRunning) &&
            ViewModel is { IsRunning: false })
        {
            ViewModel.HideViewport();
        }
    }

    private void AttachOrMoveViewport()
    {
        if (!_attached || _updating) return;
        if (DataContext is not RdpSessionViewModel vm) return;
        if (!IsVisible) return;

        _updating = true;
        try
        {
            TopLevel? topLevel = TopLevel.GetTopLevel(this);
            if (topLevel is not Window window) return;

            var origin = RenderArea.TranslatePoint(new Point(0, 0), window);
            if (origin == null) return;

            int width = (int)Math.Round(RenderArea.Bounds.Width);
            int height = (int)Math.Round(RenderArea.Bounds.Height);
            if (width <= 0 || height <= 0)
            {
                // Pas encore mesuré : on retentera au prochain changement de taille.
                Dispatcher.UIThread.Post(AttachOrMoveViewport, DispatcherPriority.Loaded);
                return;
            }

            int x = (int)Math.Round(origin.Value.X);
            int y = (int)Math.Round(origin.Value.Y);

            IPlatformHandle? handle = topLevel.TryGetPlatformHandle();
            // Avalonia nomme le handle X11 « XID » (parfois « X11 ») : c'est l'identifiant
            // de fenêtre Xlib requis par FreeRDP /parent-window.
            bool isX11 = handle != null &&
                         X11ChildWindow.IsX11 &&
                         (handle.HandleDescriptor is "XID" or "X11");

            // XID = 0 → démarrage en fenêtre externe (fallback si pas de session X11).
            vm.AttachHostWindow(isX11 ? handle!.Handle : IntPtr.Zero, x, y, width, height);
        }
        finally
        {
            _updating = false;
        }
    }
}
