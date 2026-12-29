using System.Text;
using Moskito.Sessions.Terminal;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Émulateur de terminal VT100/xterm : texte imprimable, mouvements de curseur,
/// effacements, SGR (couleurs/attributs), écran alternatif, scrollregion,
/// scrollback limité, UTF-8 morcelé entre deux lectures, extraction de sélection.
/// </summary>
public class TerminalEmulatorTests
{
    private static TerminalEmulator NewTerminal(int columns = 20, int rows = 5) => new(columns, rows);

    private static void FeedBytes(TerminalEmulator terminal, string text) =>
        terminal.Feed(Encoding.UTF8.GetBytes(text));

    // ------------------------------------------------------------------
    // Texte, retours à la ligne, tabulations
    // ------------------------------------------------------------------

    [Fact]
    public void PrintableText_FillsScreenAndMovesCursor()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abc");

        Assert.Equal("abc", terminal.GetViewLine(0).Text);
        Assert.Equal(0, terminal.CursorRow);
        Assert.Equal(3, terminal.CursorColumn);
    }

    [Fact]
    public void CarriageReturn_ReturnsToColumnZero()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abcdef\rxy");

        Assert.Equal("xycdef", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void LineFeed_MovesDownAndScrollsAtBottom()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("a\r\nb\r\nc\r\nd");

        // « a » est parti dans le scrollback, l'écran défile.
        Assert.Equal(1, terminal.ScrollbackLineCount);
        Assert.Equal("a", terminal.GetViewLine(0).Text);
        Assert.Equal("d", terminal.GetViewLine(3).Text);
    }

    [Fact]
    public void Backspace_MovesCursorBack()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abc\b\bX");

        Assert.Equal("aXc", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void Tab_MovesToNextTabStop()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\tX");

        Assert.Equal(0, terminal.CursorRow);
        Assert.Equal(9, terminal.CursorColumn); // colonne 8 puis X
    }

    [Fact]
    public void Bell_IsIgnored()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("a\ab");

        Assert.Equal("ab", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void AutoWrap_DefersWrapToNextPrintable()
    {
        TerminalEmulator terminal = NewTerminal(10, 3);
        terminal.Write("0123456789X");

        // Le retour à la ligne est différé : « X » se cale sur la ligne suivante.
        Assert.Equal("0123456789", terminal.GetViewLine(0).Text);
        Assert.Equal("X", terminal.GetViewLine(1).Text);
    }

    // ------------------------------------------------------------------
    // Curseur
    // ------------------------------------------------------------------

    [Fact]
    public void CursorPositioning_HAndF_AreEquivalent()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\x1b[3;5H");
        Assert.Equal((2, 4), (terminal.CursorRow, terminal.CursorColumn));

        terminal.Write("\x1b[2;2f");
        Assert.Equal((1, 1), (terminal.CursorRow, terminal.CursorColumn));
    }

    [Fact]
    public void CursorMovements_AreClampedToScreen()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\x1b[3;3H");

        terminal.Write("\x1b[2A"); // 2 vers le haut : ligne 0 (pas moins)
        Assert.Equal(0, terminal.CursorRow);

        terminal.Write("\x1b[10B"); // 10 vers le bas : dernière ligne
        Assert.Equal(4, terminal.CursorRow);

        terminal.Write("\x1b[50C"); // loin à droite : dernière colonne
        Assert.Equal(19, terminal.CursorColumn);

        terminal.Write("\x1b[50D"); // loin à gauche : colonne 0
        Assert.Equal(0, terminal.CursorColumn);
    }

    [Fact]
    public void SaveRestoreCursor_BringsBackPositionAndStyle()
    {
        TerminalEmulator terminal = NewTerminal();
        // \u001b partout : \x1b7 serait lu comme un unique caractère hexadécimal.
        terminal.Write("\u001b[2;3H\u001b[31m\u001b7\u001b[4;4H\u001b[0m\u001b8X");

        // Le X est écrit en (1,2) : curseur restauré puis avancé d'une colonne.
        Assert.Equal((1, 3), (terminal.CursorRow, terminal.CursorColumn));
        Assert.Equal(1, terminal.GetViewLine(1)[2].Foreground); // style rouge restauré
    }

    // ------------------------------------------------------------------
    // Effacements
    // ------------------------------------------------------------------

    [Fact]
    public void EraseLine_0ClearsFromCursor()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abcdef\x1b[1;3H\x1b[K");

        Assert.Equal("ab", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void EraseLine_1ClearsUpToCursor()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abcdef\x1b[1;3H\x1b[1K");

        Assert.Equal("   def", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void EraseLine_2ClearsWholeLine()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("abcdef\x1b[1;3H\x1b[2K");

        Assert.Equal("", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void EraseDisplay_2ClearsWholeScreen()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("un\ndeux\ntrois\x1b[2J");

        for (int row = 0; row < 3; row++)
            Assert.Equal("", terminal.GetViewLine(row).Text);
    }

    [Fact]
    public void EraseDisplay_0ClearsFromCursor()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("un\r\ndeux\r\ntrois\x1b[2;3H\x1b[J");

        Assert.Equal("un", terminal.GetViewLine(0).Text);
        Assert.Equal("de", terminal.GetViewLine(1).Text);
        Assert.Equal("", terminal.GetViewLine(2).Text);
    }

    [Fact]
    public void EraseDisplay_3AlsoClearsScrollback()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("a\nb\nc\nd");
        Assert.True(terminal.ScrollbackLineCount > 0);

        terminal.Write("\x1b[3J");
        Assert.Equal(0, terminal.ScrollbackLineCount);
    }

    // ------------------------------------------------------------------
    // SGR : couleurs et attributs
    // ------------------------------------------------------------------

    [Fact]
    public void Sgr_StandardAndBrightColors()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\x1b[31mA\x1b[91mB\x1b[44mC\x1b[104mD\x1b[0mE");

        Assert.Equal(1, terminal.GetViewLine(0)[0].Foreground); // rouge standard
        Assert.Equal(9, terminal.GetViewLine(0)[1].Foreground); // rouge vif
        Assert.Equal(4, terminal.GetViewLine(0)[2].Background); // bleu standard
        Assert.Equal(12, terminal.GetViewLine(0)[3].Background); // bleu vif
        Assert.Equal(TerminalColor.Default, terminal.GetViewLine(0)[4].Foreground);
        Assert.Equal(TerminalColor.Default, terminal.GetViewLine(0)[4].Background);
    }

    [Fact]
    public void Sgr_BoldAndInverse_AreResetBy22And27()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\x1b[1mG\x1b[22mg\x1b[7mI\x1b[27mn");

        Assert.True(terminal.GetViewLine(0)[0].Attributes.HasFlag(TerminalAttributes.Bold));
        Assert.False(terminal.GetViewLine(0)[1].Attributes.HasFlag(TerminalAttributes.Bold));
        Assert.True(terminal.GetViewLine(0)[2].Attributes.HasFlag(TerminalAttributes.Inverse));
        Assert.False(terminal.GetViewLine(0)[3].Attributes.HasFlag(TerminalAttributes.Inverse));
    }

    [Fact]
    public void Sgr_Extended256AndRgbColors()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\x1b[38;5;208mX\x1b[48;2;10;20;30mY");

        Assert.Equal(208, terminal.GetViewLine(0)[0].Foreground);
        Assert.Equal(TerminalColor.FromRgb(10, 20, 30), terminal.GetViewLine(0)[1].Background);
    }

    // ------------------------------------------------------------------
    // Modes privés
    // ------------------------------------------------------------------

    [Fact]
    public void PrivateMode25_TogglesCursorVisibility()
    {
        TerminalEmulator terminal = NewTerminal();
        Assert.True(terminal.IsCursorVisible);

        terminal.Write("\x1b[?25l");
        Assert.False(terminal.IsCursorVisible);

        terminal.Write("\x1b[?25h");
        Assert.True(terminal.IsCursorVisible);
    }

    [Fact]
    public void PrivateMode1049_SwitchesToAlternateScreenAndBack()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("principal");

        terminal.Write("\x1b[?1049h");
        Assert.True(terminal.IsAlternateScreen);
        Assert.Equal("", terminal.GetViewLine(0).Text); // écran alternatif vide

        terminal.Write("htop");
        Assert.Equal("htop", terminal.GetViewLine(0).Text);

        terminal.Write("\x1b[?1049l");
        Assert.False(terminal.IsAlternateScreen);
        Assert.Equal("principal", terminal.GetViewLine(0).Text); // contenu restauré
    }

    [Fact]
    public void AlternateScreen_HasNoScrollback()
    {
        TerminalEmulator terminal = NewTerminal(20, 3);
        terminal.Write("a\nb\nc\nd\ne"); // rempli le scrollback
        terminal.Write("\x1b[?1049h");

        // En alternatif : seules les lignes de l'écran sont affichables.
        Assert.Equal(3, terminal.TotalLineCount);
    }

    // ------------------------------------------------------------------
    // Défilement et scrollback
    // ------------------------------------------------------------------

    [Fact]
    public void Scrollback_IsCappedAt2000Lines()
    {
        TerminalEmulator terminal = NewTerminal(20, 5);
        for (int i = 0; i < 2100; i++)
            terminal.Write($"ligne{i}\n");

        Assert.Equal(TerminalEmulator.ScrollbackCapacity, terminal.ScrollbackLineCount);
    }

    [Fact]
    public void ScrollRegion_DecStbm_ScrollsWithinMargins()
    {
        TerminalEmulator terminal = NewTerminal(20, 5);
        terminal.Write("\x1b[2;4r"); // lignes 2-4 = lignes d'index 1-3
        terminal.Write("\x1b[2;1H"); // dans la région

        terminal.Write("x\r\ny\r\nz\r\nw"); // 4 sauts : un défilement dans la région

        // La ligne 0 (hors région) est intacte, la région a défilé.
        Assert.Equal("", terminal.GetViewLine(0).Text);
        Assert.Equal("y", terminal.GetViewLine(1).Text);
        Assert.Equal("z", terminal.GetViewLine(2).Text);
    }

    [Fact]
    public void InsertAndDeleteLines_ShiftRegionContent()
    {
        TerminalEmulator terminal = NewTerminal(20, 4);
        terminal.Write("a\r\nb\r\nc");

        terminal.Write("\x1b[2;1H\x1b[L"); // insertion d'une ligne sur « b »
        Assert.Equal("a", terminal.GetViewLine(0).Text);
        Assert.Equal("", terminal.GetViewLine(1).Text);
        Assert.Equal("b", terminal.GetViewLine(2).Text);

        terminal.Write("\x1b[M"); // suppression de la ligne insérée
        Assert.Equal("b", terminal.GetViewLine(1).Text);
    }

    // ------------------------------------------------------------------
    // UTF-8 et séquences
    // ------------------------------------------------------------------

    [Fact]
    public void Utf8_MultibyteSplitAcrossFeeds_IsReassembled()
    {
        TerminalEmulator terminal = NewTerminal();
        byte[] bytes = Encoding.UTF8.GetBytes("éàç");
        terminal.Feed(bytes.AsSpan(0, 1)); // octet de tête de « é » seul (séquence coupée)
        terminal.Feed(bytes.AsSpan(1));

        Assert.Equal("éàç", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void Osc_TitleSequence_IsIgnored()
    {
        TerminalEmulator terminal = NewTerminal();
        terminal.Write("\u001b]0;mon titre\u0007apres\u001b]2;autre\u001b\\");

        Assert.Equal("apres", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void DeviceStatusReport_RespondsCursorPosition()
    {
        TerminalEmulator terminal = NewTerminal();
        byte[] response = null;
        terminal.Response += (_, data) => response = data;

        terminal.Write("\x1b[3;7H\x1b[6n");

        Assert.Equal("\x1b[3;7R", Encoding.ASCII.GetString(response!));
    }

    // ------------------------------------------------------------------
    // Vue : taille, extraction de texte
    // ------------------------------------------------------------------

    [Fact]
    public void ResizeTerminal_ConservesContentAndReportsSize()
    {
        TerminalEmulator terminal = NewTerminal(20, 5);
        terminal.Write("bonjour");

        terminal.ResizeTerminal(10, 3);
        (int columns, int rows) = terminal.GetSize();

        Assert.Equal((10, 3), (columns, rows));
        Assert.Equal("bonjour", terminal.GetViewLine(0).Text);
    }

    [Fact]
    public void GetViewText_ExtractsSelectionAcrossLines()
    {
        TerminalEmulator terminal = NewTerminal(20, 5);
        terminal.Write("un\r\ndeux\r\ntrois");

        // Sélection « n » de la ligne 0 jusqu'au « de » de la ligne 1.
        string text = terminal.GetViewText(0, 1, 1, 2);

        Assert.Equal("n\nde", text);
    }

    [Fact]
    public void GetViewText_NormalizesReversedBounds()
    {
        TerminalEmulator terminal = NewTerminal(20, 5);
        terminal.Write("abcdef");

        Assert.Equal("abc", terminal.GetViewText(0, 3, 0, 0));
    }
}
