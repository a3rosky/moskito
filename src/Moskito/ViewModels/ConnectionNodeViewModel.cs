using System.Collections.ObjectModel;
using mRemoteNG.Connection;
using mRemoteNG.Container;

namespace Moskito.ViewModels;

/// <summary>
/// Nœud de l'arbre de connexions : enveloppe un ConnectionInfo/ContainerInfo du noyau
/// pour l'affichage dans le TreeView Avalonia.
/// </summary>
public class ConnectionNodeViewModel : System.ComponentModel.INotifyPropertyChanged
{
    public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;

    /// <summary>Notifie que le modèle sous-jacent a changé (nom, icône, hôte…).</summary>
    public void RaiseChanged()
    {
        PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(Name)));
        PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(ToolTip)));
        PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(IconImage)));
    }
    public ConnectionNodeViewModel(ConnectionInfo info, ConnectionNodeViewModel? parent = null)
    {
        Source = info;
        Parent = parent;
        if (info is ContainerInfo container)
        {
            foreach (ConnectionInfo child in container.Children)
                Children.Add(new ConnectionNodeViewModel(child, this));
        }
    }

    public ConnectionInfo Source { get; }

    /// <summary>Nœud parent dans l'arbre (null pour la racine).</summary>
    public ConnectionNodeViewModel? Parent { get; }

    public ObservableCollection<ConnectionNodeViewModel> Children { get; } = [];

    public string Name => string.IsNullOrEmpty(Source.Name) ? "(sans nom)" : Source.Name;

    public bool IsContainer => Source is ContainerInfo;

    /// <summary>Vrai pour le nœud racine (non supprimable, comme dans mRemoteNG).</summary>
    public bool IsRoot => Source is mRemoteNG.Tree.Root.RootNodeInfo;

    private bool _isExpanded = true;

    /// <summary>Les nœuds s'affichent dépliés au chargement (dépliable/repliable depuis la vue).</summary>
    public bool IsExpanded
    {
        get => _isExpanded;
        set
        {
            if (_isExpanded == value) return;
            _isExpanded = value;
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(IsExpanded)));
        }
    }

    private bool _isVisible = true;

    /// <summary>Vrai si le nœud est affiché (filtre du champ de recherche sous l'arbre).</summary>
    public bool IsVisible
    {
        get => _isVisible;
        set
        {
            if (_isVisible == value) return;
            _isVisible = value;
            PropertyChanged?.Invoke(this, new System.ComponentModel.PropertyChangedEventArgs(nameof(IsVisible)));
        }
    }

    /// <summary>Filtre du champ de recherche : nom, hôte ou utilisateur.</summary>
    public bool Matches(string filter)
    {
        if (string.IsNullOrWhiteSpace(filter)) return true;
        if (Name.Contains(filter, StringComparison.OrdinalIgnoreCase)) return true;
        if (IsContainer) return false;
        return (Source.Hostname?.Contains(filter, StringComparison.OrdinalIgnoreCase) ?? false) ||
               (Source.Username?.Contains(filter, StringComparison.OrdinalIgnoreCase) ?? false);
    }

    public string IconGlyph => IsContainer ? "📁" : "🖥️";

    /// <summary>Icône 16 px de la connexion : icône explicite, sinon dossier/protocole.</summary>
    public Avalonia.Media.Imaging.Bitmap? IconImage => Icons.ForConnection(Source, 16);

    public string ToolTip
    {
        get
        {
            if (IsContainer) return Name;
            return $"{Source.Hostname}:{Source.Port} ({Source.Protocol})";
        }
    }

    /// <summary>Nœud cible pour un ajout : le dossier sélectionné, sinon son parent.</summary>
    public ConnectionNodeViewModel InsertionTarget => IsContainer ? this : (Parent ?? this);

    /// <summary>Reconstruit les enfants depuis le modèle (après rechargement).</summary>
    public void RefreshChildren()
    {
        Children.Clear();
        if (Source is ContainerInfo container)
        {
            foreach (ConnectionInfo child in container.Children)
                Children.Add(new ConnectionNodeViewModel(child, this));
        }
    }
}
