using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Threading;

namespace Moskito.Sessions.Terminal;

/// <summary>
/// Contrôle de terminal réutilisable : dessine le tampon d'un
/// <see cref="TerminalEmulator"/> (fond de grille, runs de même style, curseur
/// clignotant), gère la sélection souris, le défilement avec la molette et
/// l'auto-scroll, et renvoie chaque frappe clavier via <see cref="Input"/>.
///
/// Rendu : les runs de même couleur sont regroupés en <see cref="FormattedText"/>
/// mis en cache par ligne — seul le compteur de version d'une ligne sale déclenche
/// sa reconstruction, jamais une recopie complète du tampon.
/// </summary>
public sealed class TerminalView : Control
{
    /// <summary>Émulateur dont le tampon est affiché.</summary>
    public static readonly StyledProperty<TerminalEmulator?> TerminalProperty =
        AvaloniaProperty.Register<TerminalView, TerminalEmulator?>(nameof(Terminal));

    /// <summary>Taille de la police (monospace).</summary>
    public static readonly StyledProperty<double> FontSizeProperty =
        AvaloniaProperty.Register<TerminalView, double>(nameof(FontSize), 13d);

    private static readonly Color BackgroundColor = Color.Parse("#1E1E1E");
    private static readonly Color ForegroundColor = Color.Parse("#DCDCDC");
    private static readonly Color AccentColor = Color.Parse("#007ACC");

    private static readonly Typeface TerminalTypeface =
        new(new FontFamily("Cascadia Mono, Consolas, DejaVu Sans Mono, Menlo, monospace"));

    private static readonly IBrush BackgroundBrush = new ImmutableSolidColorBrush(BackgroundColor);
    private static readonly IBrush ForegroundBrush = new ImmutableSolidColorBrush(ForegroundColor);
    private static readonly IBrush SelectionBrush = new ImmutableSolidColorBrush(AccentColor, 0.45);
    private static readonly IBrush CursorBrush = new ImmutableSolidColorBrush(AccentColor, 0.55);
    private static readonly IPen FocusPen = new Pen(new ImmutableSolidColorBrush(AccentColor), 1);
    private static readonly IPen CursorPen = new Pen(ForegroundBrush, 1);

    /// <summary>Palette xterm 256 couleurs (16 couleurs de base + cube + gris).</summary>
    private static readonly Color[] Palette = BuildPalette();

    private static readonly Dictionary<int, IBrush> BrushCache = [];

    // Cache de rendu : runs reconstruits uniquement quand la ligne change.
    private readonly ConditionalWeakTable<TerminalLine, LineCache> _runCache = new();

    private TerminalEmulator? _subscribedTerminal;
    private readonly DispatcherTimer _blinkTimer;
    private bool _blinkOn = true;
    private int _fontGeneration;

    // Mesures de la grille (police monospace).
    private double _charWidth = 7.8;
    private double _lineHeight = 15.6;
    private int _metricsGeneration = -1;

    // Défilement : position de la première ligne visible (index de vue).
    private int _viewTop;
    private bool _followTail = true;

    // Sélection souris (bornes inclusives, repères de vue).
    private bool _hasSelection;
    private bool _selecting;
    private int _anchorLine;
    private int _anchorColumn;
    private int _endLine;
    private int _endColumn;

    public TerminalView()
    {
        Focusable = true;
        Cursor = new Cursor(StandardCursorType.Ibeam);
        _blinkTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(530) };
        _blinkTimer.Tick += (_, _) =>
        {
            _blinkOn = !_blinkOn;
            InvalidateVisual();
        };
    }

    /// <summary>Frappes clavier à envoyer au serveur (octets bruts VT).</summary>
    public event Action<byte[]>? Input;

    public TerminalEmulator? Terminal
    {
        get => GetValue(TerminalProperty);
        set => SetValue(TerminalProperty, value);
    }

    public double FontSize
    {
        get => GetValue(FontSizeProperty);
        set => SetValue(FontSizeProperty, value);
    }

    static TerminalView()
    {
        AffectsRender<TerminalView>(TerminalProperty, FontSizeProperty);
        AffectsMeasure<TerminalView>(TerminalProperty, FontSizeProperty);
        TerminalProperty.Changed.AddClassHandler<TerminalView>((view, _) => view.OnTerminalChanged());
        FontSizeProperty.Changed.AddClassHandler<TerminalView>((view, _) =>
        {
            view._fontGeneration++;
            view.InvalidateMeasure();
        });
    }

    private void OnTerminalChanged()
    {
        UpdateSubscription();
        _followTail = true;
        _hasSelection = false;
        InvalidateMeasure();
        InvalidateVisual();
    }

    /// <summary>Abonne/désabonne l'invalidation de rendu au terminal courant.</summary>
    private void UpdateSubscription()
    {
        if (ReferenceEquals(_subscribedTerminal, Terminal)) return;
        if (_subscribedTerminal != null) _subscribedTerminal.Updated -= OnTerminalUpdated;
        _subscribedTerminal = Terminal;
        if (_subscribedTerminal != null) _subscribedTerminal.Updated += OnTerminalUpdated;
    }

    private void OnTerminalUpdated(object? sender, EventArgs e) => InvalidateVisual();

    protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
    {
        base.OnAttachedToVisualTree(e);
        UpdateSubscription();
        _blinkTimer.Start();
    }

    protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
    {
        _blinkTimer.Stop();
        if (_subscribedTerminal != null) _subscribedTerminal.Updated -= OnTerminalUpdated;
        _subscribedTerminal = null;
        base.OnDetachedFromVisualTree(e);
    }

    // ------------------------------------------------------------------
    // Mise en page : la grille du terminal suit la taille du contrôle
    // ------------------------------------------------------------------

    protected override Size MeasureOverride(Size availableSize)
    {
        EnsureMetrics();
        TerminalEmulator? terminal = Terminal;
        int columns = terminal?.Columns ?? 80;
        int rows = terminal?.Rows ?? 24;
        return new Size(columns * _charWidth, rows * _lineHeight);
    }

    protected override Size ArrangeOverride(Size finalSize)
    {
        EnsureMetrics();
        TerminalEmulator? terminal = Terminal;
        if (terminal != null)
        {
            int columns = Math.Max(2, (int)(finalSize.Width / _charWidth));
            int rows = Math.Max(1, (int)(finalSize.Height / _lineHeight));
            if (columns != terminal.Columns || rows != terminal.Rows)
            {
                // Hors du passage de mise en page : évite les cycles de disposition
                // (le changement de taille notifie la barre d'état).
                Dispatcher.UIThread.Post(() => terminal.ResizeTerminal(columns, rows));
            }
        }

        return base.ArrangeOverride(finalSize);
    }

    private void EnsureMetrics()
    {
        if (_metricsGeneration == _fontGeneration) return;
        FormattedText probe = new("M", CultureInfo.InvariantCulture, FlowDirection.LeftToRight,
            TerminalTypeface, FontSize, Brushes.White);
        _charWidth = probe.Width;
        _lineHeight = probe.Height;
        _metricsGeneration = _fontGeneration;
    }

    // ------------------------------------------------------------------
    // Rendu
    // ------------------------------------------------------------------

    public override void Render(DrawingContext context)
    {
        context.FillRectangle(BackgroundBrush, new Rect(Bounds.Size));
        TerminalEmulator? terminal = Terminal;
        if (terminal == null) return;
        EnsureMetrics();

        int rows = terminal.Rows;
        int total = terminal.TotalLineCount;
        int first = FirstVisibleLine(total, rows);

        for (int row = 0; row < rows; row++)
        {
            int index = first + row;
            if (index >= total) break;
            TerminalLine line = terminal.GetViewLine(index);
            List<TextRun> runs = GetRuns(line);
            double y = row * _lineHeight;

            foreach (TextRun run in runs)
            {
                if (run.Background == null) continue;
                context.FillRectangle(run.Background,
                    new Rect(run.StartColumn * _charWidth, y, run.CellCount * _charWidth, _lineHeight));
            }

            (int from, int to) = SelectionColumns(index, terminal.Columns);
            if (to > from)
            {
                context.FillRectangle(SelectionBrush,
                    new Rect(from * _charWidth, y, (to - from) * _charWidth, _lineHeight));
            }

            foreach (TextRun run in runs)
                context.DrawText(run.Text, new Point(run.StartColumn * _charWidth, y));
        }

        DrawCursor(context, terminal, first, rows);

        // État de focus : filet accentué discret autour du terminal.
        if (IsFocused)
            context.DrawRectangle(FocusPen, new Rect(Bounds.Size).Inflate(-0.5));
    }

    private void DrawCursor(DrawingContext context, TerminalEmulator terminal, int first, int rows)
    {
        if (!terminal.IsCursorVisible) return;
        int line = terminal.CursorViewLine;
        if (line < first || line >= first + rows) return; // curseur hors vue (scrollback)

        Rect cell = new(terminal.CursorColumn * _charWidth, (line - first) * _lineHeight,
            _charWidth, _lineHeight);
        if (!IsFocused)
        {
            context.DrawRectangle(CursorPen, cell); // creux sans focus
        }
        else if (_blinkOn)
        {
            context.FillRectangle(CursorBrush, cell); // bloc translucide
        }
    }

    private int FirstVisibleLine(int total, int rows)
    {
        int maxTop = Math.Max(0, total - rows);
        return _followTail ? maxTop : Math.Clamp(_viewTop, 0, maxTop);
    }

    private List<TextRun> GetRuns(TerminalLine line)
    {
        LineCache cache = _runCache.GetOrCreateValue(line);
        if (cache.Version != line.Version || cache.Generation != _fontGeneration)
        {
            cache.Runs = BuildRuns(line);
            cache.Version = line.Version;
            cache.Generation = _fontGeneration;
        }

        return cache.Runs;
    }

    /// <summary>Regroupe les cellules de style identique en runs de rendu.</summary>
    private List<TextRun> BuildRuns(TerminalLine line)
    {
        List<TextRun> runs = [];
        int columns = line.Columns;

        // Fin significative : les espaces de fin sans style ne sont pas dessinés.
        int end = columns;
        while (end > 0 && line[end - 1].IsVisuallyEmpty) end--;
        if (end == 0) return runs;

        int runStart = 0;
        TerminalCell runCell = line[0];
        for (int i = 1; i <= end; i++)
        {
            if (i < end && SameStyle(line[i], runCell)) continue;
            runs.Add(MakeRun(line, runStart, i, runCell));
            if (i < end)
            {
                runStart = i;
                runCell = line[i];
            }
        }

        return runs;
    }

    private static bool SameStyle(TerminalCell a, TerminalCell b) =>
        a.Foreground == b.Foreground && a.Background == b.Background && a.Attributes == b.Attributes;

    private TextRun MakeRun(TerminalLine line, int start, int end, TerminalCell style)
    {
        bool inverse = style.Attributes.HasFlag(TerminalAttributes.Inverse);
        int foreground = style.Foreground;
        int background = style.Background;

        IBrush textBrush;
        IBrush? backgroundBrush;
        if (inverse)
        {
            // Inverse vidéo : les deux couleurs sont échangées (défauts compris).
            textBrush = background == TerminalColor.Default ? BackgroundBrush : ResolveBrush(background);
            backgroundBrush = foreground == TerminalColor.Default ? ForegroundBrush : ResolveBrush(foreground);
        }
        else
        {
            // xterm : le gras éclaircit les couleurs 0-7 en 8-15.
            if (style.Attributes.HasFlag(TerminalAttributes.Bold) && foreground is >= 0 and <= 7)
                foreground += 8;
            textBrush = foreground == TerminalColor.Default ? ForegroundBrush : ResolveBrush(foreground);
            backgroundBrush = background == TerminalColor.Default ? null : ResolveBrush(background);
        }

        StringBuilder text = new(end - start);
        for (int i = start; i < end; i++)
            text.Append(line[i].Char == '\0' ? ' ' : line[i].Char);

        FormattedText formatted = new(text.ToString(), CultureInfo.InvariantCulture,
            FlowDirection.LeftToRight, TerminalTypeface, FontSize, textBrush);
        if (style.Attributes.HasFlag(TerminalAttributes.Bold)) formatted.SetFontWeight(FontWeight.Bold);
        if (style.Attributes.HasFlag(TerminalAttributes.Italic)) formatted.SetFontStyle(FontStyle.Italic);
        if (style.Attributes.HasFlag(TerminalAttributes.Underline))
            formatted.SetTextDecorations(TextDecorations.Underline);

        return new TextRun
        {
            Text = formatted,
            Background = backgroundBrush,
            StartColumn = start,
            CellCount = end - start,
        };
    }

    private static IBrush ResolveBrush(int color)
    {
        if (BrushCache.TryGetValue(color, out IBrush? brush)) return brush;

        Color resolved;
        if (TerminalColor.IsRgb(color))
        {
            resolved = Color.FromRgb((byte)TerminalColor.Red(color), (byte)TerminalColor.Green(color),
                (byte)TerminalColor.Blue(color));
        }
        else
        {
            resolved = Palette[Math.Clamp(color, 0, 255)];
        }

        brush = new ImmutableSolidColorBrush(resolved);
        BrushCache[color] = brush;
        return brush;
    }

    private static Color[] BuildPalette()
    {
        Color[] palette = new Color[256];
        Color[] basic =
        [
            Color.Parse("#000000"), Color.Parse("#800000"), Color.Parse("#008000"), Color.Parse("#808000"),
            Color.Parse("#000080"), Color.Parse("#800080"), Color.Parse("#008080"), Color.Parse("#c0c0c0"),
            Color.Parse("#808080"), Color.Parse("#ff0000"), Color.Parse("#00ff00"), Color.Parse("#ffff00"),
            Color.Parse("#0000ff"), Color.Parse("#ff00ff"), Color.Parse("#00ffff"), Color.Parse("#ffffff"),
        ];
        Array.Copy(basic, palette, basic.Length);

        // Cube 6×6×6 (16-231) puis niveaux de gris (232-255).
        ReadOnlySpan<byte> levels = [0, 95, 135, 175, 215, 255];
        for (int i = 0; i < 216; i++)
        {
            palette[16 + i] = Color.FromRgb(levels[i / 36], levels[i / 6 % 6], levels[i % 6]);
        }

        for (int i = 0; i < 24; i++)
        {
            byte gray = (byte)(8 + i * 10);
            palette[232 + i] = Color.FromRgb(gray, gray, gray);
        }

        return palette;
    }

    // ------------------------------------------------------------------
    // Sélection souris
    // ------------------------------------------------------------------

    private (int Line, int Column) HitTest(Point position)
    {
        TerminalEmulator? terminal = Terminal;
        if (terminal == null) return (0, 0);
        int first = FirstVisibleLine(terminal.TotalLineCount, terminal.Rows);
        int row = (int)(position.Y / _lineHeight);
        int column = (int)(position.X / _charWidth);
        int line = Math.Clamp(first + row, 0, Math.Max(0, terminal.TotalLineCount - 1));
        return (line, Math.Clamp(column, 0, terminal.Columns - 1));
    }

    /// <summary>Colonnes sélectionnées sur une ligne de vue (demi-intervalle).</summary>
    private (int From, int To) SelectionColumns(int viewLine, int columns)
    {
        if (!_hasSelection) return (0, 0);
        (int startLine, int startColumn, int endLine, int endColumn) = NormalizedSelection();
        if (viewLine < startLine || viewLine > endLine) return (0, 0);
        int from = viewLine == startLine ? Math.Clamp(startColumn, 0, columns) : 0;
        int to = viewLine == endLine ? Math.Clamp(endColumn + 1, 0, columns) : columns;
        return (from, Math.Max(from, to));
    }

    private (int StartLine, int StartColumn, int EndLine, int EndColumn) NormalizedSelection()
    {
        if (_anchorLine < _endLine || (_anchorLine == _endLine && _anchorColumn <= _endColumn))
            return (_anchorLine, _anchorColumn, _endLine, _endColumn);
        return (_endLine, _endColumn, _anchorLine, _anchorColumn);
    }

    protected override void OnPointerPressed(PointerPressedEventArgs e)
    {
        base.OnPointerPressed(e);
        Focus(NavigationMethod.Pointer);
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;

        (int line, int column) = HitTest(e.GetPosition(this));
        _anchorLine = _endLine = line;
        _anchorColumn = _endColumn = column;
        _hasSelection = true;
        _selecting = true;
        e.Pointer.Capture(this);
        InvalidateVisual();
        e.Handled = true;
    }

    protected override void OnPointerMoved(PointerEventArgs e)
    {
        base.OnPointerMoved(e);
        if (!_selecting) return;
        (int line, int column) = HitTest(e.GetPosition(this));
        if (line == _endLine && column == _endColumn) return;
        _endLine = line;
        _endColumn = column;
        InvalidateVisual();
    }

    protected override void OnPointerReleased(PointerReleasedEventArgs e)
    {
        base.OnPointerReleased(e);
        if (!_selecting) return;
        _selecting = false;
        e.Pointer.Capture(null);
        // Clic simple sans déplacement : pas de sélection.
        if (_endLine == _anchorLine && _endColumn == _anchorColumn) _hasSelection = false;
        InvalidateVisual();
    }

    protected override void OnPointerWheelChanged(PointerWheelEventArgs e)
    {
        base.OnPointerWheelChanged(e);
        TerminalEmulator? terminal = Terminal;
        if (terminal == null) return;

        int maxTop = Math.Max(0, terminal.TotalLineCount - terminal.Rows);
        if (_followTail) _viewTop = maxTop;
        _viewTop = Math.Clamp(_viewTop - (int)Math.Round(e.Delta.Y * 3), 0, maxTop);
        _followTail = _viewTop >= maxTop;
        InvalidateVisual();
        e.Handled = true;
    }

    // ------------------------------------------------------------------
    // Clavier : chaque frappe part vers le canal
    // ------------------------------------------------------------------

    protected override void OnKeyDown(KeyEventArgs e)
    {
        base.OnKeyDown(e);
        if (Terminal == null) return;

        // Copier / coller (Ctrl+Shift+C / Ctrl+Shift+V).
        if (e.KeyModifiers.HasFlag(KeyModifiers.Control) && e.KeyModifiers.HasFlag(KeyModifiers.Shift))
        {
            if (e.Key == Key.C) { CopySelection(); e.Handled = true; return; }
            if (e.Key == Key.V) { PasteAsync(); e.Handled = true; return; }
        }

        byte[]? sequence = TerminalKeyMap.GetSequence(e.Key, e.KeyModifiers);
        if (sequence is not { Length: > 0 }) return;
        Input?.Invoke(sequence);
        e.Handled = true;
    }

    protected override void OnTextInput(TextInputEventArgs e)
    {
        base.OnTextInput(e);
        if (string.IsNullOrEmpty(e.Text)) return;

        // Les caractères de contrôle sont gérés par OnKeyDown ; ici, texte seul.
        foreach (char c in e.Text)
            if (c < ' ' || c == '\x7f') return;

        Input?.Invoke(Encoding.UTF8.GetBytes(e.Text));
        e.Handled = true;
    }

    /// <summary>Copie la sélection dans le presse-papiers (Ctrl+Shift+C).</summary>
    private void CopySelection()
    {
        TerminalEmulator? terminal = Terminal;
        if (terminal == null || !_hasSelection) return;
        (int startLine, int startColumn, int endLine, int endColumn) = NormalizedSelection();
        string text = terminal.GetViewText(startLine, startColumn, endLine, endColumn + 1);
        if (text.Length == 0) return;

        IClipboard? clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard == null) return;
        DataTransfer transfer = new();
        transfer.Add(DataTransferItem.CreateText(text));
        _ = clipboard.SetDataAsync(transfer);
    }

    /// <summary>Colle le presse-papiers dans le terminal (Ctrl+Shift+V).</summary>
    private async void PasteAsync()
    {
        IClipboard? clipboard = TopLevel.GetTopLevel(this)?.Clipboard;
        if (clipboard == null) return;
        IAsyncDataTransfer? data = await clipboard.TryGetDataAsync();
        if (data == null) return;
        string? text = await data.TryGetTextAsync();
        if (string.IsNullOrEmpty(text)) return;

        // Retours à la ligne convertis en CR : la touche Entrée du terminal.
        string sanitized = text.Replace("\r\n", "\r").Replace('\n', '\r');
        Input?.Invoke(Encoding.UTF8.GetBytes(sanitized));
    }

    /// <summary>Cache de rendu d'une ligne (runs de même style + version).</summary>
    private sealed class LineCache
    {
        public int Version = -1;
        public int Generation = -1;
        public List<TextRun> Runs = [];
    }

    /// <summary>Run de texte : même style, fond optionnel, position en colonnes.</summary>
    private sealed class TextRun
    {
        public required FormattedText Text;
        public IBrush? Background;
        public int StartColumn;
        public int CellCount;
    }
}
