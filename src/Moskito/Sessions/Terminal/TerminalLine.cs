using System.Text;

namespace Moskito.Sessions.Terminal;

/// <summary>
/// Ligne du tampon d'écran : cellules + compteur de version. Le compteur permet
/// au rendu de ne reconstruire que les lignes réellement modifiées (cache par
/// ligne sale), au lieu de tout recalculer à chaque octet reçu.
/// </summary>
public sealed class TerminalLine
{
    private TerminalCell[] _cells;

    public TerminalLine(int columns)
    {
        _cells = new TerminalCell[Math.Max(1, columns)];
        Array.Fill(_cells, TerminalCell.Blank);
    }

    /// <summary>Nombre de colonnes de la ligne.</summary>
    public int Columns => _cells.Length;

    /// <summary>Compteur de mutations : incrémenté à chaque écriture dans la ligne.</summary>
    public int Version { get; private set; }

    public TerminalCell this[int column] => _cells[column];

    /// <summary>Écrit une cellule (hors bornes : ignoré).</summary>
    public void SetCell(int column, TerminalCell cell)
    {
        if ((uint)column >= (uint)_cells.Length) return;
        _cells[column] = cell;
        Version++;
    }

    /// <summary>Remplit une plage de cellules (count négatif = jusqu'à la fin).</summary>
    public void Fill(TerminalCell cell, int start = 0, int count = -1)
    {
        if (start < 0 || start >= _cells.Length) return;
        int length = count < 0 ? _cells.Length - start : Math.Min(count, _cells.Length - start);
        if (length <= 0) return;
        Array.Fill(_cells, cell, start, length);
        Version++;
    }

    /// <summary>Redimensionne la ligne : rogne ou compléte par des cellules vides.</summary>
    public void Resize(int columns)
    {
        columns = Math.Max(1, columns);
        if (columns == _cells.Length) return;
        int previous = _cells.Length;
        Array.Resize(ref _cells, columns);
        if (columns > previous)
            Array.Fill(_cells, TerminalCell.Blank, previous, columns - previous);
        Version++;
    }

    /// <summary>Texte de la ligne, espaces de fin retirés.</summary>
    public string Text
    {
        get
        {
            int end = _cells.Length;
            while (end > 0 && _cells[end - 1].IsVisuallyEmpty) end--;
            return BuildText(0, end);
        }
    }

    /// <summary>Texte d'une plage de colonnes, espaces de fin retirés (sélection souris).</summary>
    public string GetText(int startColumn, int endColumn)
    {
        int start = Math.Clamp(startColumn, 0, _cells.Length);
        int end = Math.Clamp(endColumn, start, _cells.Length);
        while (end > start && _cells[end - 1].IsVisuallyEmpty) end--;
        return BuildText(start, end);
    }

    private string BuildText(int start, int end)
    {
        StringBuilder builder = new(end - start);
        for (int i = start; i < end; i++)
            builder.Append(_cells[i].Char == '\0' ? ' ' : _cells[i].Char);
        return builder.ToString();
    }
}
