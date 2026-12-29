// Shim Linux (Moskito) : classes de protocoles réduites à leurs constantes.
// Les implémentations WinForms (ActiveX RDP, PuTTY, VNC ocx...) sont remplacées par des
// backends Linux dans Moskito ; seul le modèle (ports par défaut, énumérations de réglages)
// doit exister ici car AbstractConnectionRecord/ConnectionInfo les référencent.
// Les valeurs sont identiques à l'upstream pour garantir la compatibilité des confCons.xml.

namespace mRemoteNG.Connection.Protocol.RDP
{
    public abstract class RdpProtocol
    {
        public enum Defaults
        {
            Port = 3389
        }
    }
}

namespace mRemoteNG.Connection.Protocol.VNC
{
    public abstract class ProtocolVNC
    {
        public enum Defaults
        {
            Port = 5900
        }

        public enum SpecialKeys
        {
            CtrlAltDel,
            CtrlEsc
        }

        public enum Compression
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.NoCompression))]
            CompNone = 99,
            [System.ComponentModel.Description("0")] Comp0 = 0,
            [System.ComponentModel.Description("1")] Comp1 = 1,
            [System.ComponentModel.Description("2")] Comp2 = 2,
            [System.ComponentModel.Description("3")] Comp3 = 3,
            [System.ComponentModel.Description("4")] Comp4 = 4,
            [System.ComponentModel.Description("5")] Comp5 = 5,
            [System.ComponentModel.Description("6")] Comp6 = 6,
            [System.ComponentModel.Description("7")] Comp7 = 7,
            [System.ComponentModel.Description("8")] Comp8 = 8,
            [System.ComponentModel.Description("9")] Comp9 = 9
        }

        public enum Encoding
        {
            [System.ComponentModel.Description("Raw")] EncRaw,
            [System.ComponentModel.Description("RRE")] EncRRE,
            [System.ComponentModel.Description("CoRRE")] EncCorre,
            [System.ComponentModel.Description("Hextile")] EncHextile,
            [System.ComponentModel.Description("Zlib")] EncZlib,
            [System.ComponentModel.Description("Tight")] EncTight,
            [System.ComponentModel.Description("ZlibHex")] EncZLibHex,
            [System.ComponentModel.Description("ZRLE")] EncZRLE
        }

        public enum AuthMode
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Vnc))]
            AuthVNC,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Windows))]
            AuthWin
        }

        public enum ProxyType
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.None))]
            ProxyNone,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Http))]
            ProxyHTTP,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Socks5))]
            ProxySocks5,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.UltraVncRepeater))]
            ProxyUltra
        }

        public enum Colors
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Normal))]
            ColNormal,
            [System.ComponentModel.Description("8-bit")] Col8Bit
        }

        public enum SmartSizeMode
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.NoSmartSize))]
            SmartSNo,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Free))]
            SmartSFree,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.Aspect))]
            SmartSAspect
        }
    }
}

namespace mRemoteNG.Connection.Protocol.SSH
{
    public abstract class ProtocolSSH1
    {
        public enum Defaults { Port = 22 }
    }

    public abstract class ProtocolSSH2
    {
        public enum Defaults { Port = 22 }
    }
}

namespace mRemoteNG.Connection.Protocol.Telnet
{
    public abstract class ProtocolTelnet
    {
        public enum Defaults { Port = 23 }
    }
}

namespace mRemoteNG.Connection.Protocol.Rlogin
{
    public abstract class ProtocolRlogin
    {
        public enum Defaults { Port = 513 }
    }
}

namespace mRemoteNG.Connection.Protocol.RAW
{
    public abstract class RawProtocol
    {
        public enum Defaults { Port = 23 }
    }
}

namespace mRemoteNG.Connection.Protocol.PowerShell
{
    public abstract class ProtocolPowerShell
    {
        public enum Defaults { Port = 5985 }
    }
}

namespace mRemoteNG.Connection.Protocol.Terminal
{
    public abstract class ProtocolTerminal
    {
        public enum Defaults { Port = 22 }
    }
}

namespace mRemoteNG.Connection.Protocol.ARD
{
    public abstract class ProtocolARD
    {
        public enum Defaults { Port = 5900 }
    }
}

namespace mRemoteNG.Connection.Protocol.WSL
{
    public abstract class ProtocolWSL
    {
        public enum Defaults { Port = 0 }
    }
}

namespace mRemoteNG.Connection.Protocol
{
    public abstract class IntegratedProgram
    {
        public enum Defaults { Port = 0 }
    }
}

namespace mRemoteNG.Connection.Protocol.Http
{
    public abstract class HTTPBase
    {
        public enum RenderingEngine
        {
            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.HttpInternetExplorer))]
            IE = 1,

            [Tools.LocalizedAttributes.LocalizedDescription(nameof(Resources.Language.Language.HttpCEF))]
            EdgeChromium = 2
        }
    }

    public abstract class ProtocolHTTP
    {
        public enum Defaults { Port = 80 }
    }

    public abstract class ProtocolHTTPS
    {
        public enum Defaults { Port = 443 }
    }
}
