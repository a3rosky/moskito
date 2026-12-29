namespace Moskito.Sessions.Terminal;

/// <summary>
/// Codage des couleurs d'une cellule de terminal : <see cref="Default"/> = couleur
/// du thème, 0–255 = palette xterm, ou couleur directe RVB (SGR 38;2 / 48;2)
/// marquée par <see cref="RgbFlag"/>.
/// </summary>
public static class TerminalColor
{
    /// <summary>Couleur par défaut (celle du thème du terminal).</summary>
    public const int Default = -1;

    /// <summary>Marqueur des couleurs directes RVB.</summary>
    public const int RgbFlag = 0x1000000;

    /// <summary>Encode une couleur directe RVB.</summary>
    public static int FromRgb(int r, int g, int b) =>
        RgbFlag | (r & 0xFF) << 16 | (g & 0xFF) << 8 | (b & 0xFF);

    /// <summary>Vrai si la valeur code une couleur directe RVB.</summary>
    public static bool IsRgb(int color) => color >= RgbFlag;

    /// <summary>Composante rouge d'une couleur directe.</summary>
    public static int Red(int color) => (color >> 16) & 0xFF;

    /// <summary>Composante verte d'une couleur directe.</summary>
    public static int Green(int color) => (color >> 8) & 0xFF;

    /// <summary>Composante bleue d'une couleur directe.</summary>
    public static int Blue(int color) => color & 0xFF;
}

/// <summary>Attributs SGR d'une cellule (gras, italique, souligné, inverse…).</summary>
[Flags]
public enum TerminalAttributes : byte
{
    None = 0,
    Bold = 1,
    Dim = 2,
    Italic = 4,
    Underline = 8,
    Inverse = 16,
}

/// <summary>Cellule du tampon d'écran : caractère + style SGR.</summary>
public readonly record struct TerminalCell(char Char, int Foreground, int Background, TerminalAttributes Attributes)
{
    /// <summary>Cellule vide avec les couleurs par défaut.</summary>
    public static readonly TerminalCell Blank =
        new(' ', TerminalColor.Default, TerminalColor.Default, TerminalAttributes.None);

    /// <summary>Même style avec un autre caractère (écriture dans le tampon).</summary>
    public TerminalCell WithChar(char c) => this with { Char = c };

    /// <summary>Vrai si cellule sans rendu (espace, pas de fond, pas d'attribut).</summary>
    public bool IsVisuallyEmpty =>
        Char == ' ' && Background == TerminalColor.Default &&
        (Attributes & (TerminalAttributes.Inverse | TerminalAttributes.Underline)) == 0;
}
