using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using Avalonia.Media.Imaging;

namespace Moskito;

/// <summary>
/// Affiche une icône 16 px embarquée (Assets/Toolbar/*.png, images de mRemoteNG).
/// Contrôle minimal dessiné en Render : évite tout convertisseur de chaîne vers image
/// (inexistant en Avalonia) et reste compatible avec le binding compilé.
/// </summary>
public sealed class ToolIcon : Control
{
    public static readonly StyledProperty<string?> SourceProperty =
        AvaloniaProperty.Register<ToolIcon, string?>(nameof(Source));

    /// <summary>Nom du fichier PNG sans extension (ex. « AddItem_16x »).</summary>
    public string? Source
    {
        get => GetValue(SourceProperty);
        set => SetValue(SourceProperty, value);
    }

    static ToolIcon()
    {
        AffectsMeasure<ToolIcon>(SourceProperty);
        AffectsRender<ToolIcon>(SourceProperty);
    }

    protected override Size MeasureOverride(Size availableSize)
    {
        double size = double.IsInfinity(availableSize.Height) ? 16 : Math.Min(16, availableSize.Height);
        return new Size(double.IsNaN(Width) ? 16 : Width, double.IsNaN(Height) ? size : Height);
    }

    public override void Render(DrawingContext context)
    {
        Bitmap? bitmap = Icons.Tool(Source);
        if (bitmap == null) return;

        Rect destination = new(Bounds.Size);
        context.DrawImage(bitmap, destination, destination);
    }
}
