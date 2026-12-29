using Avalonia.Controls;
using Avalonia.Interactivity;

namespace Moskito.Views;

/// <summary>
/// Invite de mot de passe générique : titre (Target), texte d'explication (Message),
/// saisie masquée. Retourne le texte saisi ou null si annulé.
/// </summary>
public partial class PasswordPromptWindow : Window
{
    public PasswordPromptWindow()
    {
        InitializeComponent();
    }

    /// <summary>Objet concerné (ex. : « Sauvegarde — 192.0.2.10:3389 »).</summary>
    public string Target
    {
        set => TargetText.Text = value;
    }

    /// <summary>Texte d'explication sous le titre.</summary>
    public string Message
    {
        set => MessageText.Text = value;
    }

    private void OnOk(object? sender, RoutedEventArgs e)
    {
        Close(PasswordInput.Text);
    }

    private void OnCancel(object? sender, RoutedEventArgs e)
    {
        Close(null);
    }
}
