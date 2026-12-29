// Shim Linux (Moskito) : éditeur de couleur pour la grille de propriétés (upstream : WinForms
// ColorDialog). L'UI Avalonia utilisera son propre éditeur ; seul le type doit exister ici
// car il est référencé par les attributs d'AbstractConnectionRecord.
namespace mRemoteNG.UI.Controls
{
    public abstract class ConnectionInfoPropertyGrid
    {
        public class ColorStringEditor : System.Drawing.Design.UITypeEditor
        {
        }
    }
}
