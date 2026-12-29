using System.Text;
using Avalonia.Input;

namespace Moskito.Sessions;

/// <summary>
/// Correspondance clavier → codes d'échappement VT100/xterm, pour un usage
/// « comme PuTTY » : flèches, navigation, Ctrl+C, tabulations… fonctionnent dans
/// les applications terminal (vim, htop, ls --color, bash completion…).
/// </summary>
public static class TerminalKeyMap
{
    /// <summary>
    /// Retourne la séquence à envoyer pour la touche pressée, ou null si la touche
    /// doit être gérée normalement (saisie de texte, raccourcis d'interface…).
    /// </summary>
    public static byte[]? GetSequence(Key key, KeyModifiers modifiers)
    {
        bool ctrl = modifiers.HasFlag(KeyModifiers.Control);
        bool alt = modifiers.HasFlag(KeyModifiers.Alt);

        // AltGr (Ctrl+Alt) : la frappe est du texte (« @ », « € »…) — laissé à la
        // saisie TextInput, sinon elle partirait en préfixe ESC ou code de contrôle.
        if (ctrl && alt) return null;

        // Ctrl+Lettre → contrôle ASCII (Ctrl+C = 0x03, Ctrl+D = 0x04, Ctrl+Z = 0x1A…)
        if (ctrl && key is >= Key.A and <= Key.Z)
        {
            int code = key - Key.A + 1;
            return [(byte)code];
        }

        // Ctrl+touches spéciales courantes
        if (ctrl)
        {
            switch (key)
            {
                case Key.Left: return "\x1b[1;5D"u8.ToArray();
                case Key.Right: return "\x1b[1;5C"u8.ToArray();
                case Key.Up: return "\x1b[1;5A"u8.ToArray();
                case Key.Down: return "\x1b[1;5B"u8.ToArray();
                case Key.Home: return "\x1b[1;5H"u8.ToArray();
                case Key.End: return "\x1b[1;5F"u8.ToArray();
                case Key.Back: return [(byte)0x08];   // Ctrl+H
                case Key.Tab: return [(byte)0x00];          // jamais (Ctrl+Tab non géré)
                case Key.Enter: return [(byte)0x0A];
            }
        }

        // Flèches et navigation (cursor mode normal : CSI)
        switch (key)
        {
            case Key.Left: return "\x1b[D"u8.ToArray();
            case Key.Right: return "\x1b[C"u8.ToArray();
            case Key.Up: return "\x1b[A"u8.ToArray();
            case Key.Down: return "\x1b[B"u8.ToArray();
            case Key.Home: return "\x1b[H"u8.ToArray();
            case Key.End: return "\x1b[F"u8.ToArray();
            case Key.PageUp: return "\x1b[5~"u8.ToArray();
            case Key.PageDown: return "\x1b[6~"u8.ToArray();
            case Key.Insert: return "\x1b[2~"u8.ToArray();
            case Key.Delete: return "\x1b[3~"u8.ToArray();
            case Key.Tab: return [(byte)0x09];
            case Key.Back: return [(byte)0x7F];
            case Key.Escape: return [(byte)0x1B];
            case Key.Enter: return "\r"u8.ToArray();
        }

        // Alt+Lettre → ESC + lettre (raccourcis type M-x, Alt+F4 terminal…)
        if (alt && key is >= Key.A and <= Key.Z)
        {
            char letter = (char)('a' + (key - Key.A));
            return [(byte)0x1B, (byte)letter];
        }

        return null;
    }

    /// <summary>Convertit un texte saisi (champ ligne) en octets pour envoi direct.</summary>
    public static byte[] Text(string text) => Encoding.UTF8.GetBytes(text);
}
