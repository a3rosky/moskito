using Avalonia.Controls;

namespace Moskito.Sessions;

public partial class ExternalSessionView : UserControl
{
    public ExternalSessionView()
    {
        InitializeComponent();
        // Le journal défile automatiquement en fin.
        DataContextChanged += (_, _) =>
        {
            if (DataContext is ExternalSessionViewModel vm)
            {
                vm.Log.CollectionChanged += (_, _) =>
                    Avalonia.Threading.Dispatcher.UIThread.Post(() => LogScroller?.ScrollToEnd());
            }
        };
    }
}
