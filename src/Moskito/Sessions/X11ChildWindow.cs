using System.Runtime.InteropServices;

namespace Moskito.Sessions;

/// <summary>
/// Fenêtre X11 enfant créée dans la fenêtre de Moskito : sert de parent natif à
/// FreeRDP (/parent-window) pour intégrer la session RDP DANS l'onglet, à l'image
/// de mRemoteNG. Fonctionne uniquement en session X11 (le cas de Linux Mint Cinnamon).
/// </summary>
public sealed class X11ChildWindow : IDisposable
{
    private static IntPtr _display;
    private static bool _checked;
    private static XErrorHandler? _errorHandler; // ancrage GC obligatoire

    private IntPtr _window;

    /// <summary>XID de la fenêtre (0 si échec).</summary>
    public IntPtr Handle => _window;

    /// <summary>Vrai si la session est X11 et qu'une fenêtre parente est fournie.</summary>
    public static bool IsX11
    {
        get
        {
            EnsureDisplay();
            return _display != IntPtr.Zero;
        }
    }

    private static void EnsureDisplay()
    {
        if (_checked) return;
        _checked = true;
        try
        {
            _display = XOpenDisplay(IntPtr.Zero);
            if (_display != IntPtr.Zero)
            {
                // Les requêtes asynchrones peuvent échouer sur une fenêtre déjà
                // détruite : sans handler, Xlib tuerait le processus.
                _errorHandler = IgnoreXError;
                XSetErrorHandler(Marshal.GetFunctionPointerForDelegate(_errorHandler));
            }
        }
        catch
        {
            _display = IntPtr.Zero; // libX11 absente → pas d'intégration native
        }
    }

    /// <summary>Crée la fenêtre enfant dans la fenêtre native de l'application.</summary>
    public bool Create(IntPtr parentXid, int x, int y, int width, int height)
    {
        EnsureDisplay();
        if (_display == IntPtr.Zero || parentXid == IntPtr.Zero) return false;

        _window = XCreateSimpleWindow(_display, parentXid, x, y,
            (uint)Math.Max(1, width), (uint)Math.Max(1, height),
            0, IntPtr.Zero, IntPtr.Zero);
        if (_window == IntPtr.Zero) return false;

        XMapWindow(_display, _window);
        XFlush(_display);
        return true;
    }

    /// <summary>
    /// Déplace/redimensionne la fenêtre dans la fenêtre parente.
    /// Les enfants (la fenêtre de FreeRDP créée dans la nôtre) sont aussi redimensionnés :
    /// X11 ne le fait pas automatiquement, et sans ConfigureNotify FreeRDP n'envoie
    /// aucun dynamic display update au serveur (bureau distant figé + zones vides).
    /// </summary>
    public void MoveResize(int x, int y, int width, int height)
    {
        if (_display == IntPtr.Zero || _window == IntPtr.Zero) return;
        uint w = (uint)Math.Max(1, width);
        uint h = (uint)Math.Max(1, height);

        XMoveResizeWindow(_display, _window, x, y, w, h);
        ResizeChildren(w, h);
        XFlush(_display);
    }

    /// <summary>Redimensionne les fenêtres enfants (application hôte) à notre taille.</summary>
    public void ResizeChildren(uint width, uint height)
    {
        if (_display == IntPtr.Zero || _window == IntPtr.Zero) return;

        if (XQueryTree(_display, _window, out _, out _, out IntPtr children, out uint count) != 0 && count > 0)
        {
            for (uint i = 0; i < count; i++)
            {
                IntPtr child = Marshal.ReadIntPtr(children, (int)i * IntPtr.Size);
                XMoveResizeWindow(_display, child, 0, 0, width, height);
            }
            XFree(children);
        }
    }

    public void Show()
    {
        if (_display == IntPtr.Zero || _window == IntPtr.Zero) return;
        XMapWindow(_display, _window);
        XFlush(_display);
    }

    public void Hide()
    {
        if (_display == IntPtr.Zero || _window == IntPtr.Zero) return;
        XUnmapWindow(_display, _window);
        XFlush(_display);
    }

    public void Dispose()
    {
        if (_display != IntPtr.Zero && _window != IntPtr.Zero)
        {
            XDestroyWindow(_display, _window);
            XFlush(_display);
        }
        _window = IntPtr.Zero;
    }

    private delegate int XErrorHandler(IntPtr display, ref XErrorEvent errorEvent);

    private static int IgnoreXError(IntPtr display, ref XErrorEvent errorEvent) => 0;

    [StructLayout(LayoutKind.Sequential)]
    private struct XErrorEvent
    {
        public int type;
        public IntPtr display;
        public ulong resourceid;
        public ulong serial;
        public byte error_code;
        public byte request_code;
        public byte minor_code;
    }

    [DllImport("libX11.so.6")]
    private static extern IntPtr XOpenDisplay(IntPtr displayName);

    [DllImport("libX11.so.6")]
    private static extern IntPtr XCreateSimpleWindow(IntPtr display, IntPtr parent,
        int x, int y, uint width, uint height, uint borderWidth, IntPtr border, IntPtr background);

    [DllImport("libX11.so.6")]
    private static extern int XMoveResizeWindow(IntPtr display, IntPtr window, int x, int y, uint width, uint height);

    [DllImport("libX11.so.6")]
    private static extern int XMapWindow(IntPtr display, IntPtr window);

    [DllImport("libX11.so.6")]
    private static extern int XUnmapWindow(IntPtr display, IntPtr window);

    [DllImport("libX11.so.6")]
    private static extern int XDestroyWindow(IntPtr display, IntPtr window);

    [DllImport("libX11.so.6")]
    private static extern int XFlush(IntPtr display);

    [DllImport("libX11.so.6")]
    private static extern int XQueryTree(IntPtr display, IntPtr window, out IntPtr rootReturn,
        out IntPtr parentReturn, out IntPtr childrenReturn, out uint numberOfChildren);

    [DllImport("libX11.so.6")]
    private static extern int XFree(IntPtr data);

    [DllImport("libX11.so.6")]
    private static extern IntPtr XSetErrorHandler(IntPtr handler);
}
