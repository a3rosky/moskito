using System.ComponentModel;
using CommunityToolkit.Mvvm.ComponentModel;
using mRemoteNG.Connection;

namespace Moskito.ViewModels;

/// <summary>
/// Ligne de la grille de propriétés : reflette une propriété browsable du ConnectionInfo
/// sélectionné et autorise l'édition (conversion via le TypeConverter de la propriété).
/// </summary>
public partial class PropertyItemViewModel : ViewModelBase
{
    private readonly object _target;
    private readonly PropertyDescriptor _descriptor;

    private readonly System.Reflection.PropertyInfo? _inheritanceFlag;

    public PropertyItemViewModel(object target, PropertyDescriptor descriptor)
    {
        _target = target;
        _descriptor = descriptor;

        // Héritage : ConnectionInfo expose un drapeau booléen portant le même nom
        // que la propriété (Password -> Inheritance.Password) dans ConnectionInfoInheritance.
        if (target is mRemoteNG.Connection.ConnectionInfo connection)
        {
            _inheritanceFlag = connection.Inheritance?.GetType().GetProperty(descriptor.Name);
            if (_inheritanceFlag != null && _inheritanceFlag.PropertyType != typeof(bool))
                _inheritanceFlag = null;
        }

        LoadStandardValues();
    }

    /// <summary>Objet édité (ConnectionInfo ou ContainerInfo).</summary>
    public object Target => _target;

    /// <summary>Propriété touchée (pour réagir aux renommages depuis l'arbre).</summary>
    public string PropertyName => _descriptor.Name;

    /// <summary>Levée après chaque écriture réussie.</summary>
    public event Action? ValueChanged;

    /// <summary>
    /// Libellé affiché (nom localisé de la propriété). Les ressources francophones
    /// ajoutent parfois « : » en suffixe (« Nom d'hôte : ») : retiré pour la grille.
    /// </summary>
    public string Name
    {
        get
        {
            string name = _descriptor.DisplayName ?? string.Empty;
            return name.TrimEnd().TrimEnd(':').TrimEnd();
        }
    }

    /// <summary>
    /// Catégorie affichée (panneau Config, fenêtres Paramètres/Édition).
    /// Le noyau mRemoteNG préfixe les catégories de tabulations — artifice de tri du
    /// PropertyGrid WinForms (<c>LocalizedCategoryAttribute</c>) — qui se rendaient
    /// comme des sauts dans Avalonia : on les retire pour l'affichage.
    /// </summary>
    public string Category
    {
        get
        {
            string clean = (_descriptor.Category ?? string.Empty).Trim();
            return clean.Length == 0 ? "Général" : clean;
        }
    }

    /// <summary>
    /// Poids de tri repris du PropertyGrid WinForms : plus la catégorie contient de
    /// tabulations de tête, plus elle passe en premier (« Display » → 10 tabs,
    /// « Connection » → 9… les catégories sans tabulation ferment la marche).
    /// </summary>
    public int CategoryRank => CountLeadingTabs(_descriptor.Category);

    private static int CountLeadingTabs(string? value)
    {
        int count = 0;
        while (value != null && count < value.Length && value[count] == '\t') count++;
        return count;
    }

    /// <summary>Description de la propriété (zone d'aide du panneau Config, façon PropertyGrid).</summary>
    public string Description => _descriptor.Description ?? string.Empty;

    // ----- Héritage dossier -> connexion (flags ConnectionInfoInheritance) -----

    // ----- Valeurs standard (enum, icônes, Yes/No) : affichées en liste déroulante -----

    /// <summary>Vrai si le convertisseur fournit une liste de valeurs (→ ComboBox).</summary>
    public bool HasStandardValues { get; private set; }

    /// <summary>Libellés des valeurs proposés (via le TypeConverter de la propriété).</summary>
    public List<string> StandardValues { get; } = [];

    private void LoadStandardValues()
    {
        try
        {
            TypeConverter converter = _descriptor.Converter;
            if (!converter.CanConvertFrom(typeof(string))) return;
            if (!converter.GetStandardValuesSupported()) return;

            var values = converter.GetStandardValues();
            if (values == null) return;

            foreach (object? value in values)
            {
                string? label = converter.ConvertToString(value);
                if (!string.IsNullOrEmpty(label)) StandardValues.Add(label);
            }
            HasStandardValues = StandardValues.Count > 0;
        }
        catch
        {
            StandardValues.Clear();
            HasStandardValues = false;
        }
    }

    /// <summary>Vrai si un drapeau d'héritage existe pour cette propriété (nœud dans un dossier).</summary>
    public bool InheritanceAvailable =>
        _inheritanceFlag != null &&
        _target is mRemoteNG.Connection.ConnectionInfo { Inheritance: { InheritanceActive: true } };

    /// <summary>Coche « hériter du dossier » : lit/écrit le flag ; la valeur affichée suit.</summary>
    public bool Inherited
    {
        get => _inheritanceFlag != null &&
               _target is mRemoteNG.Connection.ConnectionInfo c &&
               c.Inheritance != null &&
               (bool?)_inheritanceFlag.GetValue(c.Inheritance) == true;
        set
        {
            if (_inheritanceFlag == null) return;
            if (_target is not mRemoteNG.Connection.ConnectionInfo c || c.Inheritance == null) return;
            _inheritanceFlag.SetValue(c.Inheritance, value);
            // La valeur affichée doit basculer vers la valeur héritée (ou la valeur propre),
            // et la case à cocher elle-même doit suivre (état « Tout hériter »).
            OnPropertyChanged(nameof(Inherited));
            OnPropertyChanged(nameof(Value));
            OnPropertyChanged(nameof(ValueEnabled));
        }
    }

    /// <summary>Champ désactivé quand la valeur vient du dossier hérité.</summary>
    public bool ValueEnabled => !Inherited;

    /// <summary>Vrai sur la première ligne d'une catégorie (affiche l'en-tête de groupe).</summary>
    public bool IsCategoryStart { get; set; }

    public string Value
    {
        get
        {
            try
            {
                string value = _descriptor.GetValue(_target)?.ToString() ?? string.Empty;

                // Icône : les valeurs historiques « mRemote »/« mRemoteNG » signifient
                // « icône automatique » — on n'affiche jamais ces noms.
                if (_descriptor.Name == nameof(ConnectionInfo.Icon) && Icons.IsAutoIcon(value))
                    return string.Empty;

                return value;
            }
            catch (Exception ex)
            {
                return $"<erreur : {ex.Message}>";
            }
        }
        set
        {
            try
            {
                object typed = ConvertToType(value);
                _descriptor.SetValue(_target, typed);
                ValueChanged?.Invoke();
            }
            catch
            {
                // Valeur invalide : on revient à la valeur réelle.
            }
            OnPropertyChanged(nameof(Value));
        }
    }

    /// <summary>
    /// Propriétés affichées « à l'essentiel » dans le panneau Config (panneau de gauche bas),
    /// dans l'ordre de la grille mRemoteNG. Le reste des propriétés est édité dans la
    /// fenêtre Paramètres.
    /// </summary>
    public static readonly string[] EssentialNames =
    [
        nameof(ConnectionInfo.Name),
        nameof(ConnectionInfo.Hostname),
        nameof(ConnectionInfo.Port),
        nameof(ConnectionInfo.Username),
        nameof(ConnectionInfo.Password),
        nameof(ConnectionInfo.Domain),
        nameof(ConnectionInfo.Protocol),
        nameof(ConnectionInfo.Icon),
        nameof(ConnectionInfo.Description)
    ];

    /// <summary>
    /// Construit la liste des lignes éditables d'une cible (utilisé par le panneau
    /// « Config » en bas à gauche et par la fenêtre d'édition).
    /// </summary>
    /// <param name="target">ConnectionInfo ou ContainerInfo.</param>
    /// <param name="essentialOnly">Vrai : seules les propriétés essentielles du panneau Config.</param>
    public static List<PropertyItemViewModel> BuildFor(object target, bool essentialOnly = false)
    {
        List<PropertyItemViewModel> items = [];
        foreach (PropertyDescriptor descriptor in TypeDescriptor.GetProperties(target))
        {
            if (!descriptor.IsBrowsable || descriptor.IsReadOnly) continue;
            if (essentialOnly && !EssentialNames.Contains(descriptor.Name)) continue;
            if (!IsSimpleEditableType(descriptor)) continue;
            items.Add(new PropertyItemViewModel(target, descriptor));
        }

        if (essentialOnly)
            OrderEssential(items);

        return items;
    }

    /// <summary>Trie les propriétés essentielles dans l'ordre de la grille Config de mRemoteNG.</summary>
    private static void OrderEssential(List<PropertyItemViewModel> items)
    {
        Dictionary<string, int> order = new(StringComparer.Ordinal);
        for (int i = 0; i < EssentialNames.Length; i++)
            order[EssentialNames[i]] = i;
        items.Sort((a, b) => order.GetValueOrDefault(a.PropertyName, int.MaxValue)
            .CompareTo(order.GetValueOrDefault(b.PropertyName, int.MaxValue)));
    }

    private static bool IsSimpleEditableType(PropertyDescriptor descriptor)
    {
        Type type = descriptor.PropertyType;
        if (type == typeof(string) || type == typeof(bool) || type == typeof(int) ||
            type == typeof(long) || type == typeof(double) || type == typeof(decimal) ||
            type.IsEnum)
            return true;

        // Sinon, uniquement si le convertisseur sait faire string -> type (et inverse).
        try
        {
            return descriptor.Converter.CanConvertFrom(typeof(string)) &&
                   descriptor.Converter.CanConvertTo(typeof(string));
        }
        catch
        {
            return false;
        }
    }

    private object ConvertToType(string value)
    {
        Type targetType = _descriptor.PropertyType;

        if (targetType == typeof(string)) return value;

        // Essai avec le convertisseur officiel de la propriété (Yes/No, enums, etc.)
        try
        {
            TypeConverter converter = _descriptor.Converter;
            if (converter.CanConvertFrom(typeof(string)))
                return converter.ConvertFromInvariantString(value) ?? throw new NotSupportedException();
        }
        catch
        {
            // On tente les conversions génériques ci-dessous.
        }

        if (targetType == typeof(bool))
            return bool.TryParse(value, out bool b) ? b : throw new FormatException();

        if (targetType.IsEnum)
            return Enum.Parse(targetType, value, ignoreCase: true);

        return Convert.ChangeType(value, targetType, System.Globalization.CultureInfo.InvariantCulture);
    }
}
