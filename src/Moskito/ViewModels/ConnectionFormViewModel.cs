using System.Collections.ObjectModel;
using System.ComponentModel;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using Moskito.Security;

namespace Moskito.ViewModels;

/// <summary>Choix enrichi affiché dans les listes déroulantes de l'éditeur
/// (libellé + aperçu : pastille de couleur ou icône).</summary>
public sealed record ChoiceItem(string Label, string Value, IBrush? Swatch, Bitmap? Icon);

/// <summary>
/// Formulaire structuré de la popup « Nouvelle connexion / Nouveau dossier / Éditer ».
/// Ordre des champs façon mRemoteNG modernisé : Protocole, Nom, Hôte/IP, Port,
/// Utilisateur (avec choix/ajout au coffre), Mot de passe (masqué, pré-rempli par le
/// coffre), puis les principales options ; héritage dossier visible et globalisable.
/// </summary>
public partial class ConnectionFormViewModel : ViewModelBase
{
    private readonly ConnectionInfo _target;
    private readonly MainViewModel? _main;
    private ProtocolType _lastProtocol;

    /// <summary>Levée à chaque modification du formulaire (marquage « modifié » + arbre).</summary>
    public event Action? Changed;

    public ConnectionFormViewModel(ConnectionInfo target, MainViewModel? main)
    {
        _target = target;
        _main = main;
        IsContainer = target is ContainerInfo;

        Dictionary<string, PropertyItemViewModel> all = PropertyItemViewModel.BuildFor(target)
            .ToDictionary(p => p.PropertyName, p => p, StringComparer.Ordinal);

        PropertyItemViewModel? Get(string name) => all.GetValueOrDefault(name);

        Protocol = Get(nameof(ConnectionInfo.Protocol));
        Name = Get(nameof(ConnectionInfo.Name))!;
        Hostname = Get(nameof(ConnectionInfo.Hostname));
        Port = Get(nameof(ConnectionInfo.Port));
        Username = Get(nameof(ConnectionInfo.Username));
        Password = Get(nameof(ConnectionInfo.Password));
        Domain = Get(nameof(ConnectionInfo.Domain));
        Description = Get(nameof(ConnectionInfo.Description));
        Icon = Get(nameof(ConnectionInfo.Icon));
        Panel = Get(nameof(ConnectionInfo.Panel));
        Color = Get(nameof(ConnectionInfo.Color));
        TabColor = Get(nameof(ConnectionInfo.TabColor));
        FrameColor = Get(nameof(ConnectionInfo.ConnectionFrameColor));

        _lastProtocol = target.Protocol;
        CredentialRef = target.MoskitoCredential ?? string.Empty;

        foreach (PropertyItemViewModel item in all.Values)
        {
            item.ValueChanged += OnItemChanged;
            item.PropertyChanged += (_, e) =>
            {
                if (e.PropertyName == nameof(PropertyItemViewModel.Inherited))
                    OnPropertyChanged(nameof(AllInherited));
            };
        }

        // Port : suit le protocole tant que l'utilisateur n'a pas touché à la valeur.
        if (Protocol != null && Port != null)
            Protocol.ValueChanged += SyncPortWithProtocol;

        BuildChoices();
        RefreshVault();
    }

    // ----- Cible / structure -----

    public ConnectionInfo Target => _target;

    /// <summary>Vrai pour un dossier (masque les champs de connexion).</summary>
    public bool IsContainer { get; }

    public bool IsConnection => !IsContainer;

    // ----- Lignes du formulaire (moteur PropertyItemViewModel : conversion,
    //       valeurs standard, héritage) -----

    public PropertyItemViewModel? Protocol { get; }
    public PropertyItemViewModel? Name { get; }
    public PropertyItemViewModel? Hostname { get; }
    public PropertyItemViewModel? Port { get; }
    public PropertyItemViewModel? Username { get; }
    public PropertyItemViewModel? Password { get; }
    public PropertyItemViewModel? Domain { get; }
    public PropertyItemViewModel? Description { get; }
    public PropertyItemViewModel? Icon { get; }
    public PropertyItemViewModel? Panel { get; }
    public PropertyItemViewModel? Color { get; }
    public PropertyItemViewModel? TabColor { get; }
    public PropertyItemViewModel? FrameColor { get; }

    private IEnumerable<PropertyItemViewModel> InheritableFields =>
        new PropertyItemViewModel?[] { Protocol, Hostname, Port, Username, Password, Domain, Description, Icon, Panel, Color, TabColor, FrameColor }
            .OfType<PropertyItemViewModel>()
            .Where(i => i.InheritanceAvailable);

    /// <summary>Vrai si le nœud est dans un dossier et peut hériter.</summary>
    public bool HasInheritance => InheritableFields.Any();

    /// <summary>Cocher pour hériter TOUS les champs héritables du dossier parent.</summary>
    public bool AllInherited
    {
        get
        {
            List<PropertyItemViewModel> list = [.. InheritableFields];
            return list.Count > 0 && list.All(i => i.Inherited);
        }
        set
        {
            foreach (PropertyItemViewModel item in InheritableFields)
                item.Inherited = value;
            OnPropertyChanged();
            Changed?.Invoke();
        }
    }

    // ----- Listes de choix enrichies (icônes, couleurs, panneaux) -----
    // Les combinaisons « valeur réelle + aperçu » évitent les champs vides et les
    // saisies libres : l'utilisateur choisit parmi de vraies valeurs.

    public ObservableCollection<ChoiceItem> IconChoices { get; } = [];
    public ObservableCollection<ChoiceItem> TabColorChoices { get; } = [];
    public ObservableCollection<ChoiceItem> FrameColorChoices { get; } = [];
    public ObservableCollection<ChoiceItem> PanelChoices { get; } = [];
    public ObservableCollection<ChoiceItem> ProtocolChoices { get; } = [];

    private static readonly (string Label, string Hex)[] Palette =
    [
        ("Rouge", "#E74C3C"), ("Orange", "#E67E22"), ("Jaune", "#F1C40F"),
        ("Vert", "#2ECC71"), ("Turquoise", "#1ABC9C"), ("Bleu", "#3498DB"),
        ("Bleu marine", "#2C3E50"), ("Violet", "#9B59B6"), ("Rose", "#E91E63"),
        ("Gris", "#95A5A6"), ("Blanc", "#FFFFFF"), ("Noir", "#000000")
    ];

    private void BuildChoices()
    {
        // Icônes : valeur vide = automatique (dossier / protocole).
        IconChoices.Add(new ChoiceItem("(Automatique)", string.Empty, null, null));
        foreach (string name in EmbeddedIcons.Names)
            IconChoices.Add(new ChoiceItem(name, name, null, Icons.Get(name, 16)));

        // Couleur de l'onglet : valeur vide = aucune, sinon hexadécimal.
        TabColorChoices.Add(new ChoiceItem("Aucune", string.Empty, null, null));
        foreach ((string label, string hex) in Palette)
            TabColorChoices.Add(new ChoiceItem(label, hex, new SolidColorBrush(Avalonia.Media.Color.Parse(hex)), null));

        // Couleur du cadre : valeurs de l'énuméré ConnectionFrameColor.
        FrameColorChoices.Add(new ChoiceItem("Aucune", nameof(ConnectionFrameColor.None), null, null));
        FrameColorChoices.Add(new ChoiceItem("Rouge", nameof(ConnectionFrameColor.Red), new SolidColorBrush(Avalonia.Media.Color.Parse("#E74C3C")), null));
        FrameColorChoices.Add(new ChoiceItem("Jaune", nameof(ConnectionFrameColor.Yellow), new SolidColorBrush(Avalonia.Media.Color.Parse("#F1C40F")), null));
        FrameColorChoices.Add(new ChoiceItem("Vert", nameof(ConnectionFrameColor.Green), new SolidColorBrush(Avalonia.Media.Color.Parse("#2ECC71")), null));
        FrameColorChoices.Add(new ChoiceItem("Bleu", nameof(ConnectionFrameColor.Blue), new SolidColorBrush(Avalonia.Media.Color.Parse("#3498DB")), null));
        FrameColorChoices.Add(new ChoiceItem("Violet", nameof(ConnectionFrameColor.Purple), new SolidColorBrush(Avalonia.Media.Color.Parse("#9B59B6")), null));

        // Panneau : la propriété est une étiquette libre — on propose de vraies valeurs.
        foreach (string panel in new[] { "Général", "SSH", "RDP", "VNC", "Web", "Divers" })
            PanelChoices.Add(new ChoiceItem(panel, panel, null, null));

        // Protocole : valeur = nom d'enum (attendu par le modèle), libellé localisé.
        foreach (ProtocolType protocol in Enum.GetValues<ProtocolType>())
        {
            string name = protocol.ToString();
            string label = name;
            try
            {
                label = TypeDescriptor.GetConverter(protocol).ConvertToString(protocol) ?? name;
            }
            catch
            {
                // Convertisseur muet : on garde le nom brut.
            }
            ProtocolChoices.Add(new ChoiceItem(label, name, null, null));
        }
    }

    private static ChoiceItem? FindChoice(ObservableCollection<ChoiceItem> choices, string? value)
    {
        value ??= string.Empty;
        foreach (ChoiceItem choice in choices)
            if (choice.Value == value) return choice;

        // Valeur existante hors palette (ex. couleur personnalisée) : l'ajouter.
        return null;
    }

    private ChoiceItem? SyncChoice(ObservableCollection<ChoiceItem> choices,
        PropertyItemViewModel? item, string customLabel = "Personnalisée",
        Func<string, string>? valueAlias = null)
    {
        string? value = item?.Value;
        if (value != null && valueAlias != null) value = valueAlias(value);
        ChoiceItem? found = FindChoice(choices, value);
        if (found == null && !string.IsNullOrEmpty(value))
        {
            string hex = value;
            IBrush? swatch = null;
            try { swatch = new SolidColorBrush(Avalonia.Media.Color.Parse(hex)); } catch { /* valeur non colorée */ }
            found = new ChoiceItem($"{customLabel} ({hex})", hex, swatch, null);
            choices.Add(found);
        }
        return found;
    }

    public ChoiceItem? SelectedProtocol
    {
        get => SyncChoice(ProtocolChoices, Protocol);
        set { if (Protocol != null && value != null) { Protocol.Value = value.Value; OnPropertyChanged(); } }
    }

    public ChoiceItem? SelectedIcon
    {
        get => SyncChoice(IconChoices, Icon);
        set { if (Icon != null && value != null) { Icon.Value = value.Value; OnPropertyChanged(); } }
    }

    public ChoiceItem? SelectedTabColor
    {
        get => SyncChoice(TabColorChoices, TabColor);
        set { if (TabColor != null && value != null) { TabColor.Value = value.Value; OnPropertyChanged(); } }
    }

    public ChoiceItem? SelectedFrameColor
    {
        get => SyncChoice(FrameColorChoices, FrameColor);
        set { if (FrameColor != null && value != null) { FrameColor.Value = value.Value; OnPropertyChanged(); } }
    }

    public ChoiceItem? SelectedPanel
    {
        // Valeurs héritées de l'ère anglaise (« General ») ramenées au libellé courant.
        get => SyncChoice(PanelChoices, Panel, customLabel: "Personnalisée",
            valueAlias: v => v.Equals("General", StringComparison.OrdinalIgnoreCase) ? "Général" : v);
        set { if (Panel != null && value != null) { Panel.Value = value.Value; OnPropertyChanged(); } }
    }

    // ----- Coffre à mots de passe -----

    public bool VaultAvailable => _main != null;

    public ObservableCollection<string> VaultNames { get; } = [];

    /// <summary>Référence d'identifiant du coffre portée par la connexion (MoskitoCredential).</summary>
    [ObservableProperty]
    public partial string CredentialRef { get; set; } = string.Empty;

    public bool HasCredentialRef => !string.IsNullOrEmpty(CredentialRef);

    [ObservableProperty]
    public partial string VaultStatus { get; set; } = string.Empty;

    partial void OnCredentialRefChanged(string value) => OnPropertyChanged(nameof(HasCredentialRef));

    /// <summary>Vrai si le coffre est déverrouillé (affiche le bouton « Déverrouiller »).</summary>
    public bool IsVaultUnlocked => _main?.Vault.IsUnlocked ?? false;

    /// <summary>Déverrouille le coffre depuis le menu (demande du mot de passe maître).</summary>
    [RelayCommand]
    private async Task UnlockVaultAsync()
    {
        if (await EnsureVaultUnlockedAsync())
        {
            RefreshVault();
            VaultStatus = "Coffre déverrouillé — choisissez un identifiant.";
        }
    }

    /// <summary>Recharge la liste des identifiants (appelé à l'ouverture du menu).</summary>
    public void RefreshVault()
    {
        VaultNames.Clear();
        OnPropertyChanged(nameof(IsVaultUnlocked));
        if (_main == null)
        {
            VaultStatus = string.Empty;
            return;
        }

        if (!_main.Vault.IsUnlocked)
        {
            VaultStatus = "Coffre verrouillé — le mot de passe maître sera demandé.";
            return;
        }

        foreach (string name in _main.Vault.Names())
            VaultNames.Add(name);
        VaultStatus = VaultNames.Count == 0
            ? "Coffre vide — créez un identifiant (menu Coffre)."
            : $"{VaultNames.Count} identifiant(s) disponible(s) :";
    }

    /// <summary>Déverrouille le coffre si besoin (demande du mot de passe maître).</summary>
    private async Task<bool> EnsureVaultUnlockedAsync()
    {
        if (_main == null || _main.Vault.IsUnlocked) return _main != null;
        if (_main.MasterPasswordRequestor == null)
        {
            VaultStatus = "Coffre verrouillé — déverrouillez-le (menu Coffre).";
            return false;
        }

        string? master = await _main.MasterPasswordRequestor(
            "Coffre Moskito — déverrouillage",
            "Le coffre doit être déverrouillé pour utiliser un identifiant.");
        if (master == null)
        {
            VaultStatus = "Opération annulée (coffre verrouillé).";
            return false;
        }

        try
        {
            _main.Vault.Unlock(master);
        }
        catch (VaultException ex)
        {
            VaultStatus = ex.Message;
            return false;
        }

        return true;
    }

    /// <summary>Applique un identifiant du coffre : utilisateur + mot de passe pré-rempli.</summary>
    [RelayCommand]
    private async Task PickCredentialAsync(string? credentialName)
    {
        if (_main == null || string.IsNullOrEmpty(credentialName)) return;
        if (!await EnsureVaultUnlockedAsync()) return;

        VaultItem? item = _main.Vault.Get(credentialName);
        if (item == null)
        {
            VaultStatus = $"Identifiant « {credentialName} » introuvable.";
            RefreshVault();
            return;
        }

        if (Username != null) Username.Value = item.Username;
        if (Domain != null && !string.IsNullOrEmpty(item.Domain)) Domain.Value = item.Domain;
        if (Password != null) Password.Value = item.Password;
        _target.MoskitoCredential = item.Name;
        CredentialRef = item.Name;
        VaultStatus = $"Identifiant « {item.Name} » appliqué (mot de passe pré-rempli).";
        Changed?.Invoke();
    }

    /// <summary>Retire la référence d'identifiant (les champs restent tels quels).</summary>
    [RelayCommand]
    private void ClearCredential()
    {
        _target.MoskitoCredential = string.Empty;
        CredentialRef = string.Empty;
        VaultStatus = "Référence d'identifiant retirée.";
        Changed?.Invoke();
    }

    /// <summary>
    /// Applique un identifiant Bitwarden/Vaultwarden : utilisateur, mot de passe et
    /// domaine pré-remplis + référence « bw:… » stockée dans la connexion.
    /// </summary>
    public void ApplyExternalCredential(string username, string password, string domain, string itemRef)
    {
        if (Username != null && !string.IsNullOrEmpty(username)) Username.Value = username;
        if (Domain != null && !string.IsNullOrEmpty(domain)) Domain.Value = domain;
        if (Password != null && !string.IsNullOrEmpty(password)) Password.Value = password;

        _target.MoskitoCredential = itemRef;
        CredentialRef = itemRef;
        VaultStatus = $"Identifiant Bitwarden « {itemRef} » appliqué (référence mémorisée).";
        Changed?.Invoke();
    }

    /// <summary>Ajoute l'utilisateur/mot de passe saisis au coffre.</summary>
    [RelayCommand]
    private async Task SaveToVaultAsync()
    {
        if (_main == null) return;
        string username = Username?.Value?.Trim() ?? string.Empty;
        string password = Password?.Value ?? string.Empty;
        if (username.Length == 0 && password.Length == 0)
        {
            VaultStatus = "Rien à enregistrer : saisissez au moins un utilisateur ou un mot de passe.";
            return;
        }

        if (!await EnsureVaultUnlockedAsync()) return;

        string name = username.Length > 0 ? username : $"Identifiant {_target.Hostname}";
        _main.Vault.Put(new VaultItem
        {
            Name = name,
            Username = username,
            Password = password,
            Description = $"Ajouté depuis {_target.Name}"
        });

        _target.MoskitoCredential = name;
        CredentialRef = name;
        VaultStatus = $"Enregistré dans le coffre : « {name} » (référence attachée).";
        RefreshVault();
        Changed?.Invoke();
    }

    // ----- Port piloté par le protocole -----

    private static int DefaultPort(ProtocolType protocol) => protocol switch
    {
        ProtocolType.RDP or ProtocolType.ARD => 3389,
        ProtocolType.VNC => 5900,
        ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal => 22,
        ProtocolType.Rlogin => 513,
        ProtocolType.HTTP => 80,
        ProtocolType.HTTPS => 443,
        ProtocolType.Telnet => 23,
        _ => 23
    };

    private void SyncPortWithProtocol()
    {
        if (Protocol == null || Port == null) return;
        if (!Enum.TryParse(Protocol.Value, out ProtocolType protocol)) return;

        // On n'écrase le port que s'il correspond encore au défaut de l'ancien protocole.
        if (int.TryParse(Port.Value, out int port) && port == DefaultPort(_lastProtocol))
            Port.Value = DefaultPort(protocol).ToString();
        _lastProtocol = protocol;
    }

    private void OnItemChanged()
    {
        Changed?.Invoke();
    }
}
