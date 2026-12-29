using System.Buffers;
using System.Text;

namespace Moskito.Sessions.Terminal;

/// <summary>
/// Émulateur de terminal VT100/xterm léger : tampon lignes×colonnes avec
/// scrollback, curseur, écran alternatif (?1049 pour htop/vim…) et séquences
/// usuelles (CSI, SGR, OSC). Noyau pur sans dépendance UI : le rendu est assuré
/// par <see cref="TerminalView"/>, l'alimentation par les sessions (SSH, Telnet).
/// Toutes les méthodes s'appellent depuis le thread UI (le noyau n'est pas
/// protégé contre les accès concurrents).
///
/// Séquences gérées : imprimables UTF-8, \n (défilement), \r, \b, \t, BEL ignoré ;
/// CSI A/B/C/D (mouvement), H/f (position), J (écran 0/1/2/3), K (ligne 0/1/2),
/// L/M (insertion/suppression de lignes), P/@/X (caractères), S/T (défilement),
/// m (SGR : 30-37, 90-97, 40-47, 100-107, gras, italique, souligné, inverse,
/// couleurs étendues 38/48;5;n et 38/48;2;r;g;b), h/l privés ?25 (visibilité du
/// curseur), ?7 (retour à la ligne automatique), ?1049/?1047/?47 (écran
/// alternatif), r (région de défilement), n (rapport d'état), c (identité) ;
/// ESC 7/8 (sauvegarde/restauration curseur), D/M/E (index), c (réinitialisation)
/// ; OSC (titre ignoré, requêtes de couleur 10/11 de vim).
/// </summary>
public sealed class TerminalEmulator
{
    /// <summary>Capacité du scrollback : lignes conservées au-dessus de l'écran.</summary>
    public const int ScrollbackCapacity = 2000;

    private TerminalLine[] _screen;
    private TerminalLine[]? _mainScreen; // écran principal sauvegardé (?1049)
    private readonly List<TerminalLine> _scrollback = [];
    private readonly Decoder _decoder = Encoding.UTF8.GetDecoder();

    private int _rows;
    private int _cols;
    private int _cursorRow;
    private int _cursorCol;
    private int _savedRow;
    private int _savedCol;
    private TerminalCell _savedPen = TerminalCell.Blank;
    private TerminalCell _pen = TerminalCell.Blank; // style courant (Char ignoré)
    private bool _cursorVisible = true;
    private bool _altScreen;
    private bool _autoWrap = true;
    private bool _wrapPending;
    private int _scrollTop;
    private int _scrollBottom;
    private int _mainSavedRow;
    private int _mainSavedCol;

    // État du parseur de séquences.
    private ParserState _state = ParserState.Ground;
    private readonly List<int> _csiParams = [];
    private int _csiCurrent;
    private bool _csiHasParam;
    private char _csiPrivate;
    private readonly StringBuilder _stringBuffer = new();

    private enum ParserState { Ground, Escape, Csi, Charset, Osc, OscEsc, Str, StrEsc }

    public TerminalEmulator(int columns = 80, int rows = 24)
    {
        _cols = Math.Clamp(columns, 2, 500);
        _rows = Math.Clamp(rows, 1, 300);
        _screen = CreateBlankScreen();
        _scrollBottom = _rows - 1;
    }

    /// <summary>Nombre de lignes visibles.</summary>
    public int Rows => _rows;

    /// <summary>Nombre de colonnes.</summary>
    public int Columns => _cols;

    /// <summary>Ligne du curseur (repère écran, 0 = première ligne).</summary>
    public int CursorRow => _cursorRow;

    /// <summary>Colonne du curseur (0 = première colonne).</summary>
    public int CursorColumn => _cursorCol;

    /// <summary>Visibilité du curseur (séquence privée ?25).</summary>
    public bool IsCursorVisible => _cursorVisible;

    /// <summary>Vrai si l'écran alternatif est actif (htop, vim…).</summary>
    public bool IsAlternateScreen => _altScreen;

    /// <summary>Nombre de lignes conservées dans le scrollback.</summary>
    public int ScrollbackLineCount => _scrollback.Count;

    /// <summary>
    /// Nombre total de lignes affichables : scrollback + écran, ou écran seul
    /// quand l'écran alternatif est actif (sans scrollback).
    /// </summary>
    public int TotalLineCount => _altScreen ? _rows : _scrollback.Count + _rows;

    /// <summary>Index de vue de la ligne du curseur.</summary>
    public int CursorViewLine => _altScreen ? _cursorRow : _scrollback.Count + _cursorRow;

    /// <summary>Contenu du tampon modifié (à re-rendre).</summary>
    public event EventHandler? Updated;

    /// <summary>Taille du terminal modifiée (<see cref="ResizeTerminal"/>).</summary>
    public event EventHandler? SizeChanged;

    /// <summary>Octets à renvoyer au serveur (rapports d'état, requêtes OSC).</summary>
    public event EventHandler<byte[]>? Response;

    /// <summary>Taille courante du terminal.</summary>
    public (int Columns, int Rows) GetSize() => (_cols, _rows);

    /// <summary>
    /// Redimensionne la grille (appelé par la vue quand le contrôle change de
    /// taille) : le contenu est rogné/complété, les marges de défilement
    /// réinitialisées. La réduction pousse les lignes du haut dans le scrollback.
    /// </summary>
    public void ResizeTerminal(int columns, int rows)
    {
        columns = Math.Clamp(columns, 2, 500);
        rows = Math.Clamp(rows, 1, 300);
        if (columns == _cols && rows == _rows) return;

        foreach (TerminalLine line in _screen) line.Resize(columns);
        if (_mainScreen != null)
            foreach (TerminalLine line in _mainScreen) line.Resize(columns);
        foreach (TerminalLine line in _scrollback) line.Resize(columns);

        if (rows > _rows)
        {
            TerminalLine[] grown = new TerminalLine[rows];
            Array.Copy(_screen, grown, _rows);
            for (int i = _rows; i < rows; i++) grown[i] = new TerminalLine(columns);
            _screen = grown;
        }
        else if (rows < _rows)
        {
            // Les lignes surnuméraires du haut partent dans le scrollback (écran
            // principal uniquement — l'écran alternatif n'a pas de scrollback).
            int dropped = _rows - rows;
            if (!_altScreen)
            {
                for (int i = 0; i < dropped; i++) _scrollback.Add(_screen[i]);
                TrimScrollback();
            }
            TerminalLine[] shrunk = new TerminalLine[rows];
            Array.Copy(_screen, dropped, shrunk, 0, rows);
            _screen = shrunk;
            _cursorRow = Math.Max(0, _cursorRow - dropped);
        }

        _cols = columns;
        _rows = rows;
        _scrollTop = 0;
        _scrollBottom = rows - 1;
        _cursorRow = Math.Clamp(_cursorRow, 0, rows - 1);
        _cursorCol = Math.Clamp(_cursorCol, 0, columns - 1);
        _savedRow = Math.Clamp(_savedRow, 0, rows - 1);
        _savedCol = Math.Clamp(_savedCol, 0, columns - 1);
        _wrapPending = false;

        SizeChanged?.Invoke(this, EventArgs.Empty);
        RaiseUpdated();
    }

    /// <summary>
    /// Alimente l'émulateur avec des octets bruts (UTF-8 + séquences). Un
    /// caractère multibyte coupé entre deux lectures est reconstitué.
    /// </summary>
    public void Feed(ReadOnlySpan<byte> data)
    {
        if (data.IsEmpty) return;
        char[] buffer = ArrayPool<char>.Shared.Rent(data.Length * 2 + 16);
        try
        {
            int count = _decoder.GetChars(data, buffer.AsSpan(0, buffer.Length), false);
            ProcessChars(buffer.AsSpan(0, count));
        }
        finally
        {
            ArrayPool<char>.Shared.Return(buffer);
        }

        RaiseUpdated();
    }

    /// <summary>Écrit du texte déjà décodé (messages locaux, tests).</summary>
    public void Write(string text)
    {
        if (string.IsNullOrEmpty(text)) return;
        ProcessChars(text.AsSpan());
        RaiseUpdated();
    }

    /// <summary>Ligne de la vue (0 = plus ancienne ligne du scrollback).</summary>
    public TerminalLine GetViewLine(int index)
    {
        if (_altScreen) return _screen[Math.Clamp(index, 0, _rows - 1)];
        if (index < _scrollback.Count) return _scrollback[index];
        return _screen[Math.Clamp(index - _scrollback.Count, 0, _rows - 1)];
    }

    /// <summary>
    /// Extrait le texte d'une plage de la vue (sélection souris), lignes
    /// séparées par \n et espaces de fin retirés. Les bornes peuvent être
    /// inversées (sélection de droite à gauche).
    /// </summary>
    public string GetViewText(int startLine, int startColumn, int endLine, int endColumn)
    {
        if (startLine > endLine || (startLine == endLine && startColumn > endColumn))
        {
            (startLine, startColumn, endLine, endColumn) = (endLine, endColumn, startLine, startColumn);
        }

        int last = TotalLineCount - 1;
        startLine = Math.Clamp(startLine, 0, last);
        endLine = Math.Clamp(endLine, 0, last);

        StringBuilder builder = new();
        for (int i = startLine; i <= endLine; i++)
        {
            TerminalLine line = GetViewLine(i);
            int from = i == startLine ? Math.Clamp(startColumn, 0, line.Columns - 1) : 0;
            int to = i == endLine ? Math.Clamp(endColumn, 0, line.Columns) : line.Columns;
            if (i > startLine) builder.Append('\n');
            builder.Append(line.GetText(from, to));
        }

        return builder.ToString();
    }

    // ------------------------------------------------------------------
    // Parseur
    // ------------------------------------------------------------------

    private void ProcessChars(ReadOnlySpan<char> chars)
    {
        foreach (char c in chars) ProcessChar(c);
    }

    private void ProcessChar(char c)
    {
        switch (_state)
        {
            case ParserState.Ground:
                ProcessGround(c);
                break;

            case ParserState.Escape:
                ProcessEscape(c);
                break;

            case ParserState.Csi:
                ProcessCsi(c);
                break;

            case ParserState.Charset:
                // Jeu de caractères (ESC ( x …) : ignoré, on garde UTF-8.
                _state = ParserState.Ground;
                break;

            case ParserState.Osc:
                if (c == '\a') { ApplyOsc(); _state = ParserState.Ground; }
                else if (c == '\x1b') _state = ParserState.OscEsc;
                else if (c is not ('\r' or '\n') && _stringBuffer.Length < 256) _stringBuffer.Append(c);
                break;

            case ParserState.OscEsc:
                if (c == '\\') { ApplyOsc(); _state = ParserState.Ground; }
                else { _state = ParserState.Ground; ProcessChar(c); }
                break;

            case ParserState.Str:
                // DCS/SOS/PM/APC : contenu ignoré jusqu'à la fin (ST).
                if (c == '\x1b') _state = ParserState.StrEsc;
                break;

            case ParserState.StrEsc:
                _state = c == '\\' ? ParserState.Ground : ParserState.Str;
                break;
        }
    }

    private void ProcessGround(char c)
    {
        switch (c)
        {
            case '\x1b': _state = ParserState.Escape; return;
            case '\a': return; // BEL ignoré
            case '\b': CursorBack(1); return;
            case '\t': MoveToNextTabStop(); return;
            case '\n' or '\v' or '\f': LineFeed(); return;
            case '\r': _cursorCol = 0; _wrapPending = false; return;
            case '\x0e' or '\x0f': return; // SO/SI : jeux de caractères ignorés
        }

        if (c < ' ') return; // autres contrôles ignorés
        Print(c);
    }

    private void ProcessEscape(char c)
    {
        _state = ParserState.Ground;
        switch (c)
        {
            case '[':
                ResetCsi();
                _state = ParserState.Csi;
                break;
            case ']':
                _stringBuffer.Clear();
                _state = ParserState.Osc;
                break;
            case 'P' or 'X' or '^' or '_':
                _state = ParserState.Str;
                break;
            case '(' or ')' or '*' or '+' or '#' or '%':
                _state = ParserState.Charset;
                break;
            case '7': SaveCursor(); break;
            case '8': RestoreCursor(); break;
            case 'D': LineFeed(); break;
            case 'E': LineFeed(); _cursorCol = 0; _wrapPending = false; break;
            case 'M': ReverseIndex(); break;
            case 'c': FullReset(); break;
            case 'Z': Respond("\x1b[?6c"); break; // DECID : comme CSI c
            case '=' or '>': break; // pavé numérique : ignoré
        }
    }

    private void ProcessCsi(char c)
    {
        if (c is >= '0' and <= '9')
        {
            _csiCurrent = Math.Min(_csiCurrent * 10 + (c - '0'), 9999);
            _csiHasParam = true;
        }
        else if (c is ';' or ':')
        {
            // ':' = sous-paramètre SGR (38:2::r:g:b) : traité comme un séparateur.
            _csiParams.Add(_csiHasParam ? _csiCurrent : -1);
            _csiCurrent = 0;
            _csiHasParam = false;
        }
        else if (c is '?' or '>' or '<' or '=')
        {
            _csiPrivate = c;
        }
        else if (c is >= '\x20' and <= '\x2f')
        {
            // Intermédiaires : ignorés.
        }
        else if (c is >= '@' and <= '~')
        {
            if (_csiHasParam || _csiParams.Count > 0)
                _csiParams.Add(_csiHasParam ? _csiCurrent : -1);
            DispatchCsi(c);
            ResetCsi();
            _state = ParserState.Ground;
        }
        else if (c < ' ')
        {
            ProcessGround(c); // contrôle en plein milieu de séquence (comportement xterm)
        }
    }

    private void ResetCsi()
    {
        _csiParams.Clear();
        _csiCurrent = 0;
        _csiHasParam = false;
        _csiPrivate = '\0';
    }

    /// <summary>Valeur du paramètre i, ou def si absent/manquant.</summary>
    private int N(int index, int def)
    {
        if (index >= _csiParams.Count) return def;
        int value = _csiParams[index];
        return value < 0 ? def : value;
    }

    private void DispatchCsi(char final)
    {
        switch (final)
        {
            case 'A': CursorUp(N(0, 1)); break;
            case 'B' or 'e': CursorDown(N(0, 1)); break;
            case 'C' or 'a': CursorForward(N(0, 1)); break;
            case 'D': CursorBack(N(0, 1)); break;
            case 'E': CursorDown(N(0, 1)); _cursorCol = 0; _wrapPending = false; break;
            case 'F': CursorUp(N(0, 1)); _cursorCol = 0; _wrapPending = false; break;
            case 'G' or '`': _cursorCol = Math.Clamp(N(0, 1) - 1, 0, _cols - 1); _wrapPending = false; break;
            case 'd': _cursorRow = Math.Clamp(N(0, 1) - 1, 0, _rows - 1); _wrapPending = false; break;
            case 'H' or 'f':
                _cursorRow = Math.Clamp(N(0, 1) - 1, 0, _rows - 1);
                _cursorCol = Math.Clamp(N(1, 1) - 1, 0, _cols - 1);
                _wrapPending = false;
                break;
            case 'J': EraseDisplay(N(0, 0)); break;
            case 'K': EraseLine(N(0, 0)); break;
            case 'L': InsertLines(N(0, 1)); break;
            case 'M': DeleteLines(N(0, 1)); break;
            case 'P': DeleteChars(N(0, 1)); break;
            case '@': InsertChars(N(0, 1)); break;
            case 'X': EraseChars(N(0, 1)); break;
            case 'S': ScrollUp(N(0, 1)); break;
            case 'T': ScrollDown(N(0, 1)); break;
            case 'm': ApplySgr(); break;
            case 'h': ApplyModes(true); break;
            case 'l': ApplyModes(false); break;
            case 'r': SetScrollRegion(); break;
            case 'n': DeviceStatusReport(); break;
            case 'c': Respond("\x1b[?6c"); break; // DA : VT102
            case 's': SaveCursor(); break;
            case 'u': RestoreCursor(); break;
            // Autres séquences (défilement de fenêtre, etc.) : ignorées.
        }
    }

    // ------------------------------------------------------------------
    // Curseur et défilement
    // ------------------------------------------------------------------

    private void Print(char c)
    {
        if (_wrapPending)
        {
            _wrapPending = false;
            if (_autoWrap)
            {
                _cursorCol = 0;
                LineFeed();
            }
        }

        _screen[_cursorRow].SetCell(_cursorCol, _pen.WithChar(c));
        if (_cursorCol >= _cols - 1)
        {
            if (_autoWrap) _wrapPending = true;
        }
        else
        {
            _cursorCol++;
        }
    }

    private void LineFeed()
    {
        if (_cursorRow == _scrollBottom) ScrollUp(1);
        else if (_cursorRow < _rows - 1) _cursorRow++;
    }

    private void ReverseIndex()
    {
        if (_cursorRow == _scrollTop) ScrollDown(1);
        else if (_cursorRow > 0) _cursorRow--;
    }

    private void CursorUp(int count) { _cursorRow = Math.Max(_scrollTop, _cursorRow - count); _wrapPending = false; }
    private void CursorDown(int count) { _cursorRow = Math.Min(_scrollBottom, _cursorRow + count); _wrapPending = false; }
    private void CursorForward(int count) { _cursorCol = Math.Min(_cols - 1, _cursorCol + count); _wrapPending = false; }
    private void CursorBack(int count) { _cursorCol = Math.Max(0, _cursorCol - count); _wrapPending = false; }

    private void MoveToNextTabStop()
    {
        _cursorCol = Math.Min(_cols - 1, (_cursorCol / 8 + 1) * 8);
        _wrapPending = false;
    }

    private void ScrollUp(int count)
    {
        for (int k = 0; k < count; k++)
        {
            if (_scrollTop == 0 && _scrollBottom == _rows - 1 && !_altScreen)
            {
                // Écran principal : la ligne du haut part dans le scrollback.
                // L'instance est conservée → le cache de rendu par ligne reste valable.
                _scrollback.Add(_screen[0]);
                Array.Copy(_screen, 1, _screen, 0, _rows - 1);
                _screen[_rows - 1] = new TerminalLine(_cols);
                TrimScrollback();
            }
            else
            {
                // Région de défilement ou écran alternatif : rotation dans la région.
                TerminalLine recycled = _screen[_scrollTop];
                Array.Copy(_screen, _scrollTop + 1, _screen, _scrollTop, _scrollBottom - _scrollTop);
                _screen[_scrollBottom] = recycled;
                recycled.Fill(EraseCell);
            }
        }
    }

    private void ScrollDown(int count)
    {
        for (int k = 0; k < count; k++)
        {
            TerminalLine recycled = _screen[_scrollBottom];
            Array.Copy(_screen, _scrollTop, _screen, _scrollTop + 1, _scrollBottom - _scrollTop);
            _screen[_scrollTop] = recycled;
            recycled.Fill(EraseCell);
        }
    }

    private void TrimScrollback()
    {
        if (_scrollback.Count > ScrollbackCapacity)
            _scrollback.RemoveRange(0, _scrollback.Count - ScrollbackCapacity);
    }

    // ------------------------------------------------------------------
    // Effacements
    // ------------------------------------------------------------------

    /// <summary>Cellule de remplissage pour les effacements (fond courant, BCE).</summary>
    private TerminalCell EraseCell =>
        new(' ', TerminalColor.Default, _pen.Background, TerminalAttributes.None);

    private void EraseDisplay(int mode)
    {
        switch (mode)
        {
            case 0:
                _screen[_cursorRow].Fill(EraseCell, _cursorCol);
                for (int r = _cursorRow + 1; r < _rows; r++) _screen[r].Fill(EraseCell);
                break;
            case 1:
                for (int r = 0; r < _cursorRow; r++) _screen[r].Fill(EraseCell);
                _screen[_cursorRow].Fill(EraseCell, 0, _cursorCol + 1);
                break;
            case 2:
                foreach (TerminalLine line in _screen) line.Fill(EraseCell);
                break;
            case 3:
                foreach (TerminalLine line in _screen) line.Fill(EraseCell);
                _scrollback.Clear();
                break;
        }

        _wrapPending = false;
    }

    private void EraseLine(int mode)
    {
        TerminalLine line = _screen[_cursorRow];
        switch (mode)
        {
            case 0: line.Fill(EraseCell, _cursorCol); break;
            case 1: line.Fill(EraseCell, 0, _cursorCol + 1); break;
            case 2: line.Fill(EraseCell); break;
        }

        _wrapPending = false;
    }

    private void EraseChars(int count)
    {
        count = Math.Min(count, _cols - _cursorCol);
        _screen[_cursorRow].Fill(EraseCell, _cursorCol, count);
        _wrapPending = false;
    }

    private void InsertLines(int count)
    {
        if (_cursorRow < _scrollTop || _cursorRow > _scrollBottom) return;
        count = Math.Min(count, _scrollBottom - _cursorRow + 1);
        for (int k = 0; k < count; k++)
        {
            TerminalLine recycled = _screen[_scrollBottom];
            Array.Copy(_screen, _cursorRow, _screen, _cursorRow + 1, _scrollBottom - _cursorRow);
            _screen[_cursorRow] = recycled;
            recycled.Fill(EraseCell);
        }

        _wrapPending = false;
    }

    private void DeleteLines(int count)
    {
        if (_cursorRow < _scrollTop || _cursorRow > _scrollBottom) return;
        count = Math.Min(count, _scrollBottom - _cursorRow + 1);
        for (int k = 0; k < count; k++)
        {
            TerminalLine recycled = _screen[_cursorRow];
            Array.Copy(_screen, _cursorRow + 1, _screen, _cursorRow, _scrollBottom - _cursorRow);
            _screen[_scrollBottom] = recycled;
            recycled.Fill(EraseCell);
        }

        _wrapPending = false;
    }

    private void InsertChars(int count)
    {
        count = Math.Min(count, _cols - _cursorCol);
        TerminalLine line = _screen[_cursorRow];
        for (int i = _cols - 1; i >= _cursorCol + count; i--)
            line.SetCell(i, line[i - count]);
        for (int i = 0; i < count; i++)
            line.SetCell(_cursorCol + i, EraseCell);
        _wrapPending = false;
    }

    private void DeleteChars(int count)
    {
        count = Math.Min(count, _cols - _cursorCol);
        TerminalLine line = _screen[_cursorRow];
        for (int i = _cursorCol; i < _cols - count; i++)
            line.SetCell(i, line[i + count]);
        for (int i = _cols - count; i < _cols; i++)
            line.SetCell(i, EraseCell);
        _wrapPending = false;
    }

    // ------------------------------------------------------------------
    // SGR (couleurs et attributs)
    // ------------------------------------------------------------------

    private void ApplySgr()
    {
        if (_csiParams.Count == 0)
        {
            _pen = TerminalCell.Blank;
            return;
        }

        for (int i = 0; i < _csiParams.Count; i++)
        {
            int p = N(i, 0);
            switch (p)
            {
                case 0: _pen = TerminalCell.Blank; break;
                case 1: _pen = _pen with { Attributes = _pen.Attributes | TerminalAttributes.Bold }; break;
                case 2: _pen = _pen with { Attributes = _pen.Attributes | TerminalAttributes.Dim }; break;
                case 3: _pen = _pen with { Attributes = _pen.Attributes | TerminalAttributes.Italic }; break;
                case 4: _pen = _pen with { Attributes = _pen.Attributes | TerminalAttributes.Underline }; break;
                case 7: _pen = _pen with { Attributes = _pen.Attributes | TerminalAttributes.Inverse }; break;
                case 21 or 22: _pen = _pen with { Attributes = _pen.Attributes & ~(TerminalAttributes.Bold | TerminalAttributes.Dim) }; break;
                case 23: _pen = _pen with { Attributes = _pen.Attributes & ~TerminalAttributes.Italic }; break;
                case 24: _pen = _pen with { Attributes = _pen.Attributes & ~TerminalAttributes.Underline }; break;
                case 27: _pen = _pen with { Attributes = _pen.Attributes & ~TerminalAttributes.Inverse }; break;
                case >= 30 and <= 37: _pen = _pen with { Foreground = p - 30 }; break;
                case 38: i = ParseExtendedColor(i, out int fg); _pen = _pen with { Foreground = fg }; break;
                case 39: _pen = _pen with { Foreground = TerminalColor.Default }; break;
                case >= 40 and <= 47: _pen = _pen with { Background = p - 40 }; break;
                case 48: i = ParseExtendedColor(i, out int bg); _pen = _pen with { Background = bg }; break;
                case 49: _pen = _pen with { Background = TerminalColor.Default }; break;
                case >= 90 and <= 97: _pen = _pen with { Foreground = p - 90 + 8 }; break;
                case 99: _pen = _pen with { Foreground = TerminalColor.Default }; break;
                case >= 100 and <= 107: _pen = _pen with { Background = p - 100 + 8 }; break;
                case 109: _pen = _pen with { Background = TerminalColor.Default }; break;
                // Autres attributs (9 barré, 50…) : ignorés.
            }
        }
    }

    /// <summary>
    /// Couleurs étendues SGR 38/48 : 5;n (palette) ou 2;r;g;b (RVB).
    /// Renvoie l'indice du dernier paramètre consommé.
    /// </summary>
    private int ParseExtendedColor(int index, out int color)
    {
        color = TerminalColor.Default;
        if (index + 1 >= _csiParams.Count) return index;
        int mode = _csiParams[index + 1];
        if (mode == 5 && index + 2 < _csiParams.Count)
        {
            color = Math.Clamp(N(index + 2, 0), 0, 255);
            return index + 2;
        }

        if (mode == 2 && index + 4 < _csiParams.Count)
        {
            color = TerminalColor.FromRgb(N(index + 2, 0), N(index + 3, 0), N(index + 4, 0));
            return index + 4;
        }

        return index + 1;
    }

    // ------------------------------------------------------------------
    // Modes privés, région de défilement, rapports
    // ------------------------------------------------------------------

    private void ApplyModes(bool enable)
    {
        if (_csiParams.Count == 0) return;
        for (int i = 0; i < _csiParams.Count; i++)
        {
            int mode = N(i, 0);
            if (_csiPrivate == '?')
            {
                switch (mode)
                {
                    case 7: _autoWrap = enable; break;
                    case 12: break; // clignotement du curseur : toujours actif
                    case 25: _cursorVisible = enable; break;
                    case 47 or 1047 or 1049: SetAlternateScreen(enable); break;
                    // Autres modes (?1000 souris…) : ignorés.
                }
            }
            // Modes publics (4 insertion…) : ignorés.
        }
    }

    private void SetAlternateScreen(bool enable)
    {
        if (enable == _altScreen) return;
        if (enable)
        {
            _mainScreen = _screen;
            _mainSavedRow = _cursorRow;
            _mainSavedCol = _cursorCol;
            _screen = CreateBlankScreen();
            _cursorRow = 0;
            _cursorCol = 0;
            _altScreen = true;
        }
        else
        {
            _screen = _mainScreen ?? CreateBlankScreen();
            _mainScreen = null;
            _cursorRow = Math.Clamp(_mainSavedRow, 0, _rows - 1);
            _cursorCol = Math.Clamp(_mainSavedCol, 0, _cols - 1);
            _altScreen = false;
        }

        _wrapPending = false;
    }

    private void SetScrollRegion()
    {
        int top = N(0, 1);
        int bottom = N(1, _rows);
        if (top < 1) top = 1;
        if (bottom > _rows) bottom = _rows;
        if (top >= bottom) return; // région invalide : ignorée
        _scrollTop = top - 1;
        _scrollBottom = bottom - 1;
        _cursorRow = 0;
        _cursorCol = 0;
        _wrapPending = false;
    }

    private void DeviceStatusReport()
    {
        int mode = N(0, 0);
        if (mode == 5) Respond("\x1b[0n");
        else if (mode == 6) Respond($"\x1b[{_cursorRow + 1};{_cursorCol + 1}R");
    }

    private void SaveCursor()
    {
        _savedRow = _cursorRow;
        _savedCol = _cursorCol;
        _savedPen = _pen;
    }

    private void RestoreCursor()
    {
        _cursorRow = Math.Clamp(_savedRow, 0, _rows - 1);
        _cursorCol = Math.Clamp(_savedCol, 0, _cols - 1);
        _pen = _savedPen;
        _wrapPending = false;
    }

    private void FullReset()
    {
        if (_mainScreen != null)
        {
            _screen = _mainScreen;
            _mainScreen = null;
            _altScreen = false;
        }

        foreach (TerminalLine line in _screen) line.Fill(TerminalCell.Blank);
        _cursorRow = 0;
        _cursorCol = 0;
        _pen = TerminalCell.Blank;
        _savedPen = TerminalCell.Blank;
        _savedRow = 0;
        _savedCol = 0;
        _scrollTop = 0;
        _scrollBottom = _rows - 1;
        _autoWrap = true;
        _cursorVisible = true;
        _wrapPending = false;
    }

    /// <summary>OSC : titre de fenêtre ignoré, requêtes de couleur 10/11 (vim) servies.</summary>
    private void ApplyOsc()
    {
        string data = _stringBuffer.ToString();
        _stringBuffer.Clear();
        int separator = data.IndexOf(';');
        string codeText = separator < 0 ? data : data[..separator];
        string rest = separator < 0 ? string.Empty : data[(separator + 1)..];
        if (!int.TryParse(codeText, out int code)) return;

        if (rest == "?")
        {
            // Réponses avec les couleurs du thème du terminal (fond sombre).
            if (code == 11) Respond("\x1b]11;rgb:1e1e/1e1e/1e1e\x1b\\");
            else if (code == 10) Respond("\x1b]10;rgb:dcdc/dcdc/dcdc\x1b\\");
        }
    }

    private void Respond(string response) =>
        Response?.Invoke(this, Encoding.ASCII.GetBytes(response));

    private TerminalLine[] CreateBlankScreen()
    {
        TerminalLine[] screen = new TerminalLine[_rows];
        for (int i = 0; i < _rows; i++) screen[i] = new TerminalLine(_cols);
        return screen;
    }

    private void RaiseUpdated() => Updated?.Invoke(this, EventArgs.Empty);
}
