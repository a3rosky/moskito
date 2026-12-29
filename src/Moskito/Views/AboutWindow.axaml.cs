using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Moskito.Views;

public partial class AboutWindow : Window
{
    public AboutWindow()
    {
        InitializeComponent();
        Opened += (_, _) =>
        {
            if (PathsText != null)
                PathsText.Text = $"Fichier de connexions : {PathDisplay.Shorten(ViewModels.MainViewModel.ConnectionsFilePath)}";
        };
    }

    private void OnCloseClick(object? sender, RoutedEventArgs e) => Close();
}
