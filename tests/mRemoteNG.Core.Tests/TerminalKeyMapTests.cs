using System.Text;
using Avalonia.Input;
using Moskito.Sessions;
using Xunit;

namespace Moskito.Tests;

/// <summary>
/// Codage clavier VT100/xterm : flèches, navigation, Ctrl+lettre, Alt+lettre,
/// Entrée, Tab, retour arrière — et la garde AltGr (texte, pas de séquence).
/// </summary>
public class TerminalKeyMapTests
{
    [Theory]
    [InlineData(Key.Up, "\x1b[A")]
    [InlineData(Key.Down, "\x1b[B")]
    [InlineData(Key.Right, "\x1b[C")]
    [InlineData(Key.Left, "\x1b[D")]
    [InlineData(Key.Home, "\x1b[H")]
    [InlineData(Key.End, "\x1b[F")]
    [InlineData(Key.PageUp, "\x1b[5~")]
    [InlineData(Key.PageDown, "\x1b[6~")]
    [InlineData(Key.Insert, "\x1b[2~")]
    [InlineData(Key.Delete, "\x1b[3~")]
    public void SpecialKeys_SendCursorSequences(Key key, string expected)
    {
        byte[] sequence = TerminalKeyMap.GetSequence(key, KeyModifiers.None);

        Assert.Equal(Encoding.ASCII.GetBytes(expected), sequence);
    }

    [Fact]
    public void EnterSendsCarriageReturn_TabSendsTab_BackSendsDelete()
    {
        Assert.Equal("\r"u8.ToArray(), TerminalKeyMap.GetSequence(Key.Enter, KeyModifiers.None));
        Assert.Equal([(byte)0x09], TerminalKeyMap.GetSequence(Key.Tab, KeyModifiers.None));
        Assert.Equal([(byte)0x7F], TerminalKeyMap.GetSequence(Key.Back, KeyModifiers.None));
        Assert.Equal([(byte)0x1B], TerminalKeyMap.GetSequence(Key.Escape, KeyModifiers.None));
    }

    [Fact]
    public void CtrlLetter_SendsAsciiControlCodes()
    {
        Assert.Equal([(byte)0x03], TerminalKeyMap.GetSequence(Key.C, KeyModifiers.Control)); // Ctrl+C
        Assert.Equal([(byte)0x04], TerminalKeyMap.GetSequence(Key.D, KeyModifiers.Control)); // Ctrl+D
        Assert.Equal([(byte)0x1A], TerminalKeyMap.GetSequence(Key.Z, KeyModifiers.Control)); // Ctrl+Z
    }

    [Fact]
    public void AltLetter_SendsEscapePrefix()
    {
        Assert.Equal([(byte)0x1B, (byte)'b'], TerminalKeyMap.GetSequence(Key.B, KeyModifiers.Alt));
    }

    [Fact]
    public void CtrlArrows_SendModifiedSequences()
    {
        Assert.Equal("\x1b[1;5D"u8.ToArray(), TerminalKeyMap.GetSequence(Key.Left, KeyModifiers.Control));
        Assert.Equal("\x1b[1;5A"u8.ToArray(), TerminalKeyMap.GetSequence(Key.Up, KeyModifiers.Control));
    }

    [Fact]
    public void AltGr_IsTreatedAsTextInput()
    {
        // AltGr = Ctrl+Alt : la frappe est du texte (« @ », « € ») — aucune séquence.
        Assert.Null(TerminalKeyMap.GetSequence(Key.D2, KeyModifiers.Control | KeyModifiers.Alt));
        Assert.Null(TerminalKeyMap.GetSequence(Key.Q, KeyModifiers.Control | KeyModifiers.Alt));
    }

    [Fact]
    public void PlainLetters_AreLeftToTextInput()
    {
        Assert.Null(TerminalKeyMap.GetSequence(Key.A, KeyModifiers.None));
    }
}
