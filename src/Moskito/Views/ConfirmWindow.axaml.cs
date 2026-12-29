using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Moskito.Views;

/// <summary>Boîte de confirmation réductible (utilisée avant suppressions…).</summary>
public partial class ConfirmWindow : Window
{
    // Ctor par défaut exigé par le runtime loader XAML (jamais utilisé en pratique).
    public ConfirmWindow() : this(string.Empty, string.Empty) { }

    public ConfirmWindow(string title, string message)
    {
        InitializeComponent();
        Title = title;
        MessageText.Text = message;
    }

    private void OnYes(object? sender, RoutedEventArgs e) => Close(true);

    private void OnNo(object? sender, RoutedEventArgs e) => Close(false);
}
