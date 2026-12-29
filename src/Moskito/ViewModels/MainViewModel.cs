using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using mRemoteNG.Config.Serializers;
using mRemoteNG.Config.Serializers.ConnectionSerializers.Xml;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using mRemoteNG.Security;
using mRemoteNG.Security.SymmetricEncryption;
using mRemoteNG.Tree;
using mRemoteNG.Tree.Root;
using Moskito.Security;

namespace Moskito.ViewModels;

public partial class MainViewModel : ViewModelBase
{
    /// <summary>Fichier de connexions de Moskito (~/.config/Moskito/connections.xml sur Linux).</summary>
    public static string ConnectionsFilePath { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),
        "Moskito", "connections.xml");

    /// <summary>Ouvre la fenêtre d'édition des propriétés (câblé par la vue).</summary>
    public Action<ConnectionInfo>? EditRequestor { get; set; }

    /// <summary>Demande un mot de passe absent du fichier (câblé par la vue).</summary>
    public Func<ConnectionInfo, Task<string?>>? PasswordRequestor { get; set; }

    /// <summary>Demande confirmation avant une action destructive (câblé par la vue).</summary>
    public Func<string, string, Task<bool>>? ConfirmRequestor { get; set; }

    /// <summary>Demande le mot de passe maître du coffre (câblé par la vue).</summary>
    public Func<string, string, Task<string?>>? MasterPasswordRequestor { get; set; }

    /// <summary>Coffre à mots de passe (identifiants chiffrés, réutilisables).</summary>
    public Security.VaultService Vault { get; } = new();

    /// <summary>
    /// Service Bitwarden/Vaultwarden (CLI <c>bw</c>) — instance partagée entre
    /// l'éditeur de connexion et l'ouverture de session (le jeton de déverrouillage
    /// vit en mémoire et se réutilise d'un écran à l'autre).
    /// </summary>
    public Services.Bitwarden.BitwardenVaultService Bitwarden { get; } = new();

    /// <summary>Options de l'application (partagées, fichier options.json).</summary>
    public AppOptions Options => AppOptions.Current;

    [ObservableProperty]
    public partial string StatusText { get; set; } = "Prêt";

    [ObservableProperty]
    public partial bool IsModified { get; set; }

    // ----- Disposition (panneaux masquables, barre de connexion rapide) -----

    [ObservableProperty]
    public partial bool IsQuickConnectVisible { get; set; } = false;

    [ObservableProperty]
    public partial bool IsConnectionsPanelVisible { get; set; } = true;

    [ObservableProperty]
    public partial bool IsConfigPanelVisible { get; set; } = true;

    // ----- Connexion rapide (barre du haut, façon Quick Connect de mRemoteNG) -----

    /// <summary>Liste des protocoles proposée par la barre de connexion rapide.</summary>
    public string[] ProtocolNames { get; } = Enum.GetNames<ProtocolType>();

    [ObservableProperty]
    public partial string QuickConnectHost { get; set; } = string.Empty;

    [ObservableProperty]
    public partial string QuickConnectProtocol { get; set; } = nameof(ProtocolType.RDP);

    // ----- Recherche dans l'arbre + aide du panneau Config -----

    [ObservableProperty]
    public partial string SearchText { get; set; } = string.Empty;

    /// <summary>Synthèse affichée dans la barre d'état (nombre de connexions affichées).</summary>
    [ObservableProperty]
    public partial string SearchSummary { get; set; } = string.Empty;


    [ObservableProperty]
    public partial ConnectionNodeViewModel? SelectedNode { get; set; }

    [ObservableProperty]
    public partial TabViewModel? SelectedTab { get; set; }

    public ObservableCollection<ConnectionNodeViewModel> TreeRoots { get; } = [];

    public ObservableCollection<TabViewModel> OpenTabs { get; } = [];

    /// <summary>Panneau « Session » : infos dynamiques de l'onglet sélectionné.</summary>
    public SessionInfoViewModel SessionInfo { get; } = new();

    partial void OnSelectedTabChanged(TabViewModel? value) => SessionInfo.Attach(value);

    /// <summary>Vrai tant qu'aucun onglet n'est ouvert (affiche l'état vide).</summary>
    public bool HasNoOpenTabs => OpenTabs.Count == 0;

    private ConnectionTreeModel _model = new();

    public ConnectionTreeModel Model => _model;

    public MainViewModel()
    {
        OpenTabs.CollectionChanged += (_, _) => OnPropertyChanged(nameof(HasNoOpenTabs));
        LoadFromDisk();
    }

    // ----- Chargement / enregistrement -----

    private void LoadFromDisk()
    {
        try
        {
            if (File.Exists(ConnectionsFilePath))
            {
                string xml = File.ReadAllText(ConnectionsFilePath);
                XmlConnectionsDeserializer deserializer = new(() => string.Empty.ConvertToSecureString());
                ConnectionTreeModel loaded = deserializer.Deserialize(xml);
                if (loaded != null)
                {
                    _model = loaded;
                    StatusText = $"Fichier de connexions chargé : {PathDisplay.Shorten(ConnectionsFilePath)}";
                }
                else
                {
                    _model = CreateEmptyModel();
                    StatusText = "Fichier de connexions illisible (mot de passe maître ?) — arbre vide.";
                }
            }
            else
            {
                _model = CreateEmptyModel();
                StatusText = "Premier démarrage : aucun fichier de connexions, arbre vide créé.";
            }
        }
        catch (Exception ex)
        {
            _model = CreateEmptyModel();
            StatusText = $"Erreur de chargement : {ex.Message}";
        }

        RebuildTree();
    }

    private static ConnectionTreeModel CreateEmptyModel()
    {
        ConnectionTreeModel model = new();
        model.AddRootNode(new RootNodeInfo(RootNodeType.Connection));
        return model;
    }

    [RelayCommand]
    private void Reload()
    {
        LoadFromDisk();
    }

    [RelayCommand]
    private void Save()
    {
        try
        {
            RootNodeInfo? root = _model.RootNodes.OfType<RootNodeInfo>().FirstOrDefault();
            if (root == null)
            {
                root = new RootNodeInfo(RootNodeType.Connection);
                _model.AddRootNode(root);
            }

            string xml = new XmlConnectionSerializerFactory()
                .Build(new AeadCryptographyProvider(), _model)
                .Serialize(root);

            string directory = Path.GetDirectoryName(ConnectionsFilePath)!;
            Directory.CreateDirectory(directory);
            File.WriteAllText(ConnectionsFilePath, xml);
            IsModified = false;
            StatusText = $"Enregistré : {PathDisplay.Shorten(ConnectionsFilePath)}";
        }
        catch (Exception ex)
        {
            StatusText = $"Erreur d'enregistrement : {ex.Message}";
        }
    }

    /// <summary>Importe un fichier de connexions externe (ex. confCons.xml d'une machine Windows).</summary>
    public void ImportFromFile(string path)
    {
        try
        {
            string xml = File.ReadAllText(path);
            XmlConnectionsDeserializer deserializer = new(() => string.Empty.ConvertToSecureString());
            ConnectionTreeModel loaded = deserializer.Deserialize(xml, import: true);
            if (loaded == null)
            {
                StatusText = $"Import impossible (mot de passe ?) : {PathDisplay.Shorten(path)}";
                return;
            }

            // On remplace le modèle courant par le fichier importé.
            _model = loaded;
            RebuildTree();
            IsModified = false;
            StatusText = $"Importé : {PathDisplay.Shorten(path)}";
        }
        catch (Exception ex)
        {
            StatusText = $"Erreur d'import : {ex.Message}";
        }
    }

    /// <summary>
    /// Importe un export CSV (Remote Desktop Manager / mRemoteNG / RustConn) dans
    /// l'arbre courant : les groupes « A\B » deviennent des dossiers imbriqués.
    /// </summary>
    public void ImportFromCsv(string path)
    {
        try
        {
            string csv = CsvConnectionsImporter.ReadFileText(path);
            RootNodeInfo? root = _model.RootNodes.OfType<RootNodeInfo>().FirstOrDefault();
            if (root == null)
            {
                root = new RootNodeInfo(RootNodeType.Connection);
                _model.AddRootNode(root);
            }

            CsvConnectionsImporter.ImportResult result =
                new CsvConnectionsImporter().ImportInto(root, csv);

            RebuildTree();
            IsModified = true;
            StatusText = $"Import CSV ({Path.GetFileName(path)}) : {result.ConnectionCount} connexion(s), " +
                         $"{result.FolderCount} dossier(s) — à enregistrer (Fichier → Enregistrer)";
            if (result.Warnings.Count > 0)
                StatusText += $" — {result.Warnings.Count} avertissement(s) (journal de la console)";
            foreach (string warning in result.Warnings)
                Console.WriteLine($"[Import CSV] {warning}");
        }
        catch (Exception ex)
        {
            StatusText = $"Erreur d'import CSV : {ex.Message}";
        }
    }

    /// <summary>Enregistre le modèle courant dans un chemin choisi par l'utilisateur.</summary>
    public void SaveAs(string path)
    {
        try
        {
            RootNodeInfo? root = _model.RootNodes.OfType<RootNodeInfo>().FirstOrDefault();
            if (root == null)
            {
                root = new RootNodeInfo(RootNodeType.Connection);
                _model.AddRootNode(root);
            }

            string xml = new XmlConnectionSerializerFactory()
                .Build(new AeadCryptographyProvider(), _model)
                .Serialize(root);
            File.WriteAllText(path, xml);
            IsModified = false;
            StatusText = $"Enregistré : {PathDisplay.Shorten(path)}";
        }
        catch (Exception ex)
        {
            StatusText = $"Erreur d'enregistrement : {ex.Message}";
        }
    }

    private void RebuildTree()
    {
        TreeRoots.Clear();
        foreach (RootNodeInfo rootNode in _model.RootNodes.OfType<RootNodeInfo>())
            TreeRoots.Add(new ConnectionNodeViewModel(rootNode));
        SelectedNode = null;
        ApplySearchFilter();
    }

    // ----- Recherche dans l'arbre (champ sous l'arbre, façon Search de mRemoteNG) -----

    partial void OnSearchTextChanged(string value) => ApplySearchFilter();

    /// <summary>Masque les nœuds qui ne correspondent pas au filtre (dossiers conservés si un descendant matche).</summary>
    private void ApplySearchFilter()
    {
        string filter = (SearchText ?? string.Empty).Trim();
        foreach (ConnectionNodeViewModel root in TreeRoots)
            FilterNode(root, filter);

        int visible = TreeRoots.Sum(CountVisibleLeaves);
        SearchSummary = filter.Length == 0
            ? string.Empty
            : $"{visible} connexion(s) affichée(s)";
    }

    private static void FilterNode(ConnectionNodeViewModel node, string filter)
    {
        if (filter.Length == 0)
        {
            node.IsVisible = true;
            foreach (ConnectionNodeViewModel child in node.Children)
                FilterNode(child, filter);
            return;
        }

        bool match = node.Matches(filter);
        if (match && node.IsContainer)
        {
            // Un dossier correspondant affiche tous ses descendants.
            node.IsVisible = true;
            foreach (ConnectionNodeViewModel child in node.Children)
                ForceVisible(child);
            return;
        }

        bool anyChildVisible = false;
        foreach (ConnectionNodeViewModel child in node.Children)
        {
            FilterNode(child, filter);
            anyChildVisible |= child.IsVisible;
        }

        node.IsVisible = match || anyChildVisible;
    }

    private static void ForceVisible(ConnectionNodeViewModel node)
    {
        node.IsVisible = true;
        foreach (ConnectionNodeViewModel child in node.Children)
            ForceVisible(child);
    }

    private static int CountVisibleLeaves(ConnectionNodeViewModel node)
    {
        if (!node.IsVisible) return 0;
        if (!node.IsContainer) return 1;
        return node.Children.Sum(CountVisibleLeaves);
    }

    // ----- Déplier / replier tout l'arbre -----

    [RelayCommand]
    private void ExpandAll() => SetExpanded(TreeRoots, true);

    [RelayCommand]
    private void CollapseAll() => SetExpanded(TreeRoots, false);

    private static void SetExpanded(IEnumerable<ConnectionNodeViewModel> nodes, bool expanded)
    {
        foreach (ConnectionNodeViewModel node in nodes)
        {
            node.IsExpanded = expanded;
            SetExpanded(node.Children, expanded);
        }
    }

    // ----- Connexion rapide -----

    /// <summary>Port par défaut du protocole (barre de connexion rapide).</summary>
    private static int DefaultPort(ProtocolType protocol) => protocol switch
    {
        ProtocolType.RDP or ProtocolType.ARD => 3389,
        ProtocolType.VNC => 5900,
        ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal => 22,
        ProtocolType.Rlogin => 513,
        ProtocolType.HTTP => 80,
        ProtocolType.HTTPS => 443,
        _ => 23
    };

    [RelayCommand]
    private async Task QuickConnectAsync()
    {
        string host = (QuickConnectHost ?? string.Empty).Trim();
        if (host.Length == 0)
        {
            StatusText = "Connexion rapide : saisissez un hôte ou une adresse IP.";
            return;
        }

        if (!Enum.TryParse(QuickConnectProtocol, out ProtocolType protocol))
            protocol = ProtocolType.RDP;

        // Session éphémère : comme mRemoteNG, la connexion rapide n'est pas ajoutée à l'arbre.
        ConnectionInfo connection = new()
        {
            Name = host,
            Hostname = host,
            Protocol = protocol,
            Port = DefaultPort(protocol)
        };

        await OpenConnectionAsync(connection);
    }

    // ----- Propriétés -----

    /// <summary>Rafraîchit l'affichage du nœud sélectionné (après édition dans la popup).</summary>
    public void RefreshSelectedNode()
    {
        SelectedNode?.RaiseChanged();
    }

    // ----- État déplié/replié de l'arbre (mémorisé à la fermeture) -----

    /// <summary>Chemins des dossiers dépliés (« A/B »), séparés par « | ».</summary>
    public string CollectExpandedState()
    {
        List<string> paths = [];
        foreach (ConnectionNodeViewModel root in TreeRoots)
            CollectExpanded(root, root.Name, paths);
        return string.Join('|', paths);
    }

    private static void CollectExpanded(ConnectionNodeViewModel node, string path, List<string> paths)
    {
        if (node.IsExpanded && node.Children.Any(c => c.IsContainer))
            paths.Add(path);
        foreach (ConnectionNodeViewModel child in node.Children)
            CollectExpanded(child, path + "/" + child.Name, paths);
    }

    /// <summary>Restaure l'état déplié/replié (vide = comportement par défaut).</summary>
    public void ApplyExpandedState(string? state)
    {
        if (string.IsNullOrEmpty(state)) return;

        HashSet<string> open = new(state.Split('|', StringSplitOptions.RemoveEmptyEntries),
            StringComparer.OrdinalIgnoreCase);
        foreach (ConnectionNodeViewModel root in TreeRoots)
            ApplyExpanded(root, root.Name, open);
    }

    private static void ApplyExpanded(ConnectionNodeViewModel node, string path, HashSet<string> open)
    {
        // Un nœud reste déplié s'il est dans l'état mémorisé ou s'il contient un
        // nœud mémorisé (les ancêtres des dossiers ouverts restent ouverts).
        node.IsExpanded = open.Contains(path) || open.Any(p => p.StartsWith(path + "/", StringComparison.OrdinalIgnoreCase));
        foreach (ConnectionNodeViewModel child in node.Children)
            ApplyExpanded(child, path + "/" + child.Name, open);
    }

    // ----- Actions sur l'arbre (boutons, clic droit) -----

    /// <summary>Nœud cible des actions : le dossier sélectionné, sinon son parent.</summary>
    private ConnectionNodeViewModel? InsertionTarget => SelectedNode?.InsertionTarget ?? TreeRoots.FirstOrDefault();

    private void MarkModified(string status)
    {
        IsModified = true;
        StatusText = $"{status} — modifications non enregistrées (Fichier → Enregistrer)";
    }

    [RelayCommand]
    private void AddConnection()
    {
        ConnectionNodeViewModel? target = InsertionTarget;
        if (target?.Source is not ContainerInfo container) return;

        ConnectionInfo connection = new()
        {
            Name = "Nouvelle connexion",
            Hostname = "",
            Protocol = ProtocolType.RDP,
            Port = 3389
        };
        container.AddChild(connection);

        ConnectionNodeViewModel node = new(connection, target);
        target.Children.Add(node);
        target.IsExpanded = true;
        SelectedNode = node;
        MarkModified("Connexion ajoutée");
        // Édition immédiate, comme dans mRemoteNG (le panneau config se remplit sur la sélection).
        EditRequestor?.Invoke(connection);
    }

    [RelayCommand]
    private void AddFolder()
    {
        ConnectionNodeViewModel? target = InsertionTarget;
        if (target?.Source is not ContainerInfo container) return;

        ContainerInfo folder = new() { Name = "Nouveau dossier" };
        container.AddChild(folder);

        ConnectionNodeViewModel node = new(folder, target);
        target.Children.Add(node);
        target.IsExpanded = true;
        SelectedNode = node;
        MarkModified("Dossier ajouté");
        EditRequestor?.Invoke(folder);
    }

    [RelayCommand]
    private void DuplicateNode()
    {
        ConnectionNodeViewModel? node = SelectedNode;
        if (node?.Parent?.Source is not ContainerInfo parent) return;

        ConnectionInfo copy = node.Source.Clone();
        copy.Name = $"{node.Source.Name} (copie)";
        parent.AddChild(copy);

        ConnectionNodeViewModel copyVm = new(copy, node.Parent);
        node.Parent.Children.Add(copyVm);
        SelectedNode = copyVm;
        MarkModified($"Dupliqué : {node.Name}");
    }

    [RelayCommand]
    private async Task DeleteNode()
    {
        ConnectionNodeViewModel? node = SelectedNode;
        if (node == null || node.IsRoot || node.Parent?.Source is not ContainerInfo parent) return;

        if (ConfirmRequestor != null)
        {
            bool confirmed = await ConfirmRequestor(
                "Supprimer",
                $"Supprimer « {node.Name} » ?" +
                (node.IsContainer && node.Children.Count > 0
                    ? $"\n({node.Children.Count} élément(s) contenus seront aussi supprimés.)"
                    : ""));
            if (!confirmed) return;
        }

        parent.RemoveChild(node.Source);
        node.Parent?.Children.Remove(node);
        SelectedNode = node.Parent;
        MarkModified($"Supprimé : {node.Name}");
    }

    [RelayCommand]
    private void LockVault()
    {
        if (!Vault.IsUnlocked) return;
        Vault.Lock();
        StatusText = "Coffre verrouillé.";
    }

    [RelayCommand]
    private void EditNode()
    {
        if (SelectedNode != null) EditRequestor?.Invoke(SelectedNode.Source);
    }

    // ----- Onglets / ouverture de session -----

    [RelayCommand]
    private async Task ConnectSelectedAsync()
    {
        if (SelectedNode == null || SelectedNode.IsContainer) return;
        await OpenConnectionAsync(SelectedNode.Source);
    }

    /// <summary>Protocoles dont l'authentification passe par un mot de passe Moskito.</summary>
    private static bool RequiresStoredPassword(ProtocolType protocol) =>
        protocol is ProtocolType.RDP or ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal;

    public async Task OpenConnectionAsync(ConnectionInfo connection)
    {
        // Un onglet déjà ouvert pour cette connexion ? On se contente de le sélectionner.
        TabViewModel? existing = OpenTabs.FirstOrDefault(t => ReferenceEquals(t.Connection, connection));
        if (existing != null)
        {
            SelectedTab = existing;
            return;
        }

        // --- Identifiant du coffre : resolution des identifiants reutilisables ---
        ConnectionInfo sessionTarget = connection;
        if (!string.IsNullOrEmpty(connection.MoskitoCredential))
        {
            // Référence Bitwarden/Vaultwarden (« bw:… ») : identifiants tirés du
            // coffre externe, résolus à l'ouverture de la session.
            if (Services.Bitwarden.BitwardenReference.IsReference(connection.MoskitoCredential))
            {
                Services.Bitwarden.BitwardenCredential? bw = await ResolveBitwardenAsync(connection.MoskitoCredential);
                if (bw == null) return; // statut d'erreur déjà affiché

                sessionTarget = connection.Clone();
                if (string.IsNullOrEmpty(sessionTarget.Username)) sessionTarget.Username = bw.Username;
                if (string.IsNullOrEmpty(sessionTarget.Domain)) sessionTarget.Domain = bw.Domain;
                if (string.IsNullOrEmpty(sessionTarget.Password)) sessionTarget.Password = bw.Password;
            }
            else
            {
                // Identifiant du coffre Moskito intégré.
                if (!Vault.IsUnlocked)
                {
                    if (MasterPasswordRequestor == null)
                    {
                        StatusText = "Coffre verrouillé : déverrouillez-le (menu Coffre).";
                        return;
                    }
                    string? master = await MasterPasswordRequestor(
                        "Coffre Moskito — déverrouillage",
                        $"L'identifiant « {connection.MoskitoCredential} » est protégé par le mot de passe maître du coffre.");
                    if (master == null)
                    {
                        StatusText = $"Connexion annulée (coffre verrouillé) : {connection.Name}";
                        return;
                    }
                    try
                    {
                        Vault.Unlock(master);
                    }
                    catch (VaultException ex)
                    {
                        StatusText = ex.Message;
                        return;
                    }
                }

                VaultItem? identity = Vault.Get(connection.MoskitoCredential);
                if (identity == null)
                {
                    StatusText = $"Identifiant « {connection.MoskitoCredential} » introuvable dans le coffre.";
                    return;
                }

                // Jamais de mutation du modele : on clone pour la session.
                sessionTarget = connection.Clone();
                if (string.IsNullOrEmpty(sessionTarget.Username)) sessionTarget.Username = identity.Username;
                if (string.IsNullOrEmpty(sessionTarget.Domain)) sessionTarget.Domain = identity.Domain;
                if (string.IsNullOrEmpty(sessionTarget.Password)) sessionTarget.Password = identity.Password;
            }
        }

        // Mot de passe absent du fichier (cas typique : mRemoteNG demandait à la connexion).
        // Exception SSH : les clés de ~/.ssh font foi — ouverture directe, comme avec Pageant.
        bool sshKeysSuffice =
            sessionTarget.Protocol is ProtocolType.SSH1 or ProtocolType.SSH2 or ProtocolType.Terminal &&
            Sessions.SshSessionViewModel.HasUsableKeys();

        string? password = sessionTarget.Password;
        if (!sshKeysSuffice &&
            string.IsNullOrEmpty(password) && RequiresStoredPassword(sessionTarget.Protocol) && PasswordRequestor != null)
        {
            password = await PasswordRequestor(connection);
            if (password == null)
            {
                StatusText = $"Connexion annulée : {connection.Name}";
                return;
            }
        }

        // Session sur la cible resolue, reference d'origine conservee pour la deduplication.
        TabViewModel tab = new(sessionTarget, password, connection);
        tab.CloseRequested += () => CloseTabFromSession(tab);
        OpenTabs.Add(tab);
        SelectedTab = tab;
        StatusText = $"Session ouverte : {tab.Connection.Protocol} — {tab.Connection.Hostname}:{tab.Connection.Port}";
    }

    /// <summary>
    /// Résout une référence Bitwarden (« bw:… ») au moyen de la CLI <c>bw</c>.
    /// Si le coffre est verrouillé ou la session expirée, demande le mot de passe
    /// maître puis relance la résolution. Retourne null en cas d'échec (le statut
    /// d'erreur est alors déjà affiché dans la barre d'état).
    /// </summary>
    private async Task<Services.Bitwarden.BitwardenCredential?> ResolveBitwardenAsync(string reference)
    {
        try
        {
            return await Bitwarden.ResolveAsync(reference);
        }
        catch (Services.Bitwarden.BitwardenVaultException ex) when (
            ex.Reason is Services.Bitwarden.BitwardenErrorReason.Locked
                or Services.Bitwarden.BitwardenErrorReason.SessionExpired
                or Services.Bitwarden.BitwardenErrorReason.NotLoggedIn)
        {
            if (MasterPasswordRequestor == null)
            {
                StatusText = "Coffre Bitwarden verrouillé : déverrouillez-le (menu Coffre).";
                return null;
            }

            string? master = await MasterPasswordRequestor(
                "Coffre Bitwarden — déverrouillage",
                ex.Message);
            if (master == null)
            {
                StatusText = "Connexion annulée (coffre Bitwarden verrouillé).";
                return null;
            }

            try
            {
                await Bitwarden.UnlockAsync(master);
                return await Bitwarden.ResolveAsync(reference);
            }
            catch (Services.Bitwarden.BitwardenVaultException ex2)
            {
                StatusText = ex2.Message;
                return null;
            }
        }
        catch (Services.Bitwarden.BitwardenVaultException ex)
        {
            StatusText = ex.Message;
            return null;
        }
    }

    /// <summary>
    /// Ferme un onglet à la demande de sa session (déconnexion RDP : l'onglet ne doit
    /// pas rester affiché sur le journal de fin de session).
    /// </summary>
    private void CloseTabFromSession(TabViewModel tab)
    {
        if (!OpenTabs.Contains(tab)) return;
        OpenTabs.Remove(tab);
        tab.Dispose();
        if (ReferenceEquals(SelectedTab, tab) || SelectedTab == null)
            SelectedTab = OpenTabs.LastOrDefault();
        StatusText = $"Session terminée — onglet fermé : {tab.Title}";
    }

    [RelayCommand]
    private void CloseTab(TabViewModel tab)
    {
        OpenTabs.Remove(tab);
        tab.Dispose();
        SelectedTab = OpenTabs.LastOrDefault();
        StatusText = $"Onglet fermé : {tab.Title}";
    }

    [RelayCommand]
    private void CloseSelectedTab()
    {
        if (SelectedTab == null) return;
        CloseTab(SelectedTab);
    }

    [RelayCommand]
    private void CloseOtherTabs()
    {
        if (SelectedTab == null) return;
        foreach (TabViewModel tab in OpenTabs.Where(t => !ReferenceEquals(t, SelectedTab)).ToList())
        {
            OpenTabs.Remove(tab);
            tab.Dispose();
        }
        StatusText = "Tous les autres onglets sont fermés.";
    }

    /// <summary>Ferme toutes les sessions (à la sortie de l'application).</summary>
    public void CloseAllTabs()
    {
        foreach (TabViewModel tab in OpenTabs.ToList())
            CloseTab(tab);
    }
}
