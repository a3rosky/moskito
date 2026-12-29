using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using mRemoteNG.Connection;
using mRemoteNG.Connection.Protocol;
using mRemoteNG.Container;
using mRemoteNG.Tree;
using mRemoteNG.Tree.Root;

namespace mRemoteNG.Config.Serializers
{
    /// <summary>
    /// Importe un export CSV de gestionnaire de connexions distantes — format Remote
    /// Desktop Manager / mRemoteNG (en-têtes : ConnectionType, Name, Group, Host, Port,
    /// CredentialUserName, CredentialDomain, CredentialPassword, Description, URL,
    /// WebUrl…). Les lignes « Dossier » et les chemins « Groupe\Sous-groupe » deviennent
    /// des dossiers imbriqués ; chaque connexion est créée avec son protocole, son
    /// domaine et ses identifiants.
    /// </summary>
    public class CsvConnectionsImporter
    {
        /// <summary>Compteurs et avertissements d'un import.</summary>
        public class ImportResult
        {
            public int RowCount { get; internal set; }
            public int ConnectionCount { get; internal set; }
            public int FolderCount { get; internal set; }
            public List<string> Warnings { get; } = new List<string>();
        }

        private static readonly Dictionary<string, string> HeaderAliases =
            new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase)
            {
                ["connectiontype"] = "ConnectionType",
                ["name"] = "Name",
                ["group"] = "Group",
                ["folder"] = "Group",
                ["host"] = "Host",
                ["hostname"] = "Host",
                ["port"] = "Port",
                ["credentialusername"] = "CredentialUserName",
                ["username"] = "CredentialUserName",
                ["credentialdomain"] = "CredentialDomain",
                ["domain"] = "CredentialDomain",
                ["credentialpassword"] = "CredentialPassword",
                ["password"] = "CredentialPassword",
                ["description"] = "Description",
                ["url"] = "URL",
                ["weburl"] = "WebUrl",
            };

        // ----- Entrées publiques -----

        /// <summary>Construit un modèle d'arbre complet à partir du CSV.</summary>
        public ConnectionTreeModel Import(string csvContent)
        {
            ConnectionTreeModel model = new ConnectionTreeModel();
            RootNodeInfo root = new RootNodeInfo(RootNodeType.Connection);
            model.AddRootNode(root);
            ImportInto(root, csvContent);
            return model;
        }

        /// <summary>Ajoute le contenu du CSV dans un conteneur existant (racine, dossier…).</summary>
        public ImportResult ImportInto(ContainerInfo target, string csvContent)
        {
            ImportResult result = new ImportResult();
            List<Dictionary<string, string>> rows = ParseCsv(csvContent);
            result.RowCount = rows.Count;
            if (rows.Count == 0) return result;

            Dictionary<string, ContainerInfo> folders =
                new Dictionary<string, ContainerInfo>(StringComparer.OrdinalIgnoreCase);

            foreach (Dictionary<string, string> row in rows)
            {
                string type = Get(row, "ConnectionType").Trim();
                string name = Get(row, "Name").Trim();
                string group = Get(row, "Group").Trim();
                if (name.Length == 0 && group.Length == 0) continue;

                if (IsFolderType(type))
                {
                    // Convention RDM/mRemoteNG : le « Group » d'une ligne dossier est le
                    // chemin COMPLET du dossier (« A\B ») — sinon on le traite comme parent.
                    string folderPath = group.Length == 0 ? name
                        : LastSegment(group).Equals(name, StringComparison.OrdinalIgnoreCase)
                            ? group
                            : Combine(group, name);

                    // Le dossier (et ses parents manquants) est créé par ResolveFolder.
                    ContainerInfo folder = ResolveFolder(target, folderPath, folders, result);
                    ApplyDescription(folder, Get(row, "Description"));
                    ApplyCredentials(folder, row);
                    continue;
                }

                ContainerInfo parent = ResolveFolder(target, group, folders, result);
                ConnectionInfo connection = BuildConnection(row, name, result);
                parent.AddChild(connection);
                result.ConnectionCount++;
            }

            return result;
        }

        /// <summary>
        /// Lit un fichier CSV en détectant l'encodage (UTF-8 avec ou sans BOM,
        /// repli Windows-1252 pour les exports historiques).
        /// </summary>
        public static string ReadFileText(string path)
        {
            byte[] bytes = File.ReadAllBytes(path);
            int start = bytes.Length >= 3 && bytes[0] == 0xEF && bytes[1] == 0xBB && bytes[2] == 0xBF ? 3 : 0;
            try
            {
                return new UTF8Encoding(false, true).GetString(bytes, start, bytes.Length - start);
            }
            catch (DecoderFallbackException)
            {
                Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
                return Encoding.GetEncoding(1252).GetString(bytes, start, bytes.Length - start);
            }
        }

        // ----- Dossiers -----

        private static bool IsFolderType(string type) =>
            type.Equals("Dossier", StringComparison.OrdinalIgnoreCase) ||
            type.Equals("Folder", StringComparison.OrdinalIgnoreCase) ||
            type.Equals("Container", StringComparison.OrdinalIgnoreCase);

        private static string Combine(string group, string name)
        {
            group = group.Trim().Trim('\\', '/');
            name = name.Trim().Trim('\\', '/');
            return group.Length == 0 ? name : name.Length == 0 ? group : group + "\\" + name;
        }

        private static string LastSegment(string path)
        {
            string[] parts = (path ?? string.Empty).Split(new[] { '\\', '/' },
                StringSplitOptions.RemoveEmptyEntries);
            return parts.Length == 0 ? string.Empty : parts[parts.Length - 1].Trim();
        }

        /// <summary>Crée (ou réutilise) la chaîne de dossiers d'un chemin « A\B\C ».</summary>
        private static ContainerInfo ResolveFolder(ContainerInfo target, string path,
            Dictionary<string, ContainerInfo> folders, ImportResult result)
        {
            ContainerInfo current = target;
            string accumulated = string.Empty;

            foreach (string raw in (path ?? string.Empty).Split(new[] { '\\', '/' },
                         StringSplitOptions.RemoveEmptyEntries))
            {
                string segment = raw.Trim();
                if (segment.Length == 0) continue;

                accumulated = accumulated.Length == 0 ? segment : accumulated + "\\" + segment;
                if (folders.TryGetValue(accumulated, out ContainerInfo known))
                {
                    current = known;
                    continue;
                }

                ContainerInfo folder = new ContainerInfo { Name = segment };
                current.AddChild(folder);
                folders[accumulated] = folder;
                result.FolderCount++;
                current = folder;
            }

            return current;
        }

        private static void ApplyDescription(ConnectionInfo node, string description)
        {
            if (!string.IsNullOrWhiteSpace(description))
                node.Description = description.Trim();
        }

        /// <summary>Reporte les identifiants du CSV (le cas échéant) sur un dossier.</summary>
        private static void ApplyCredentials(ConnectionInfo node, Dictionary<string, string> row)
        {
            string username = Get(row, "CredentialUserName").Trim();
            string domain = Get(row, "CredentialDomain").Trim();
            string password = Get(row, "CredentialPassword");
            if (username.Length > 0) node.Username = username;
            if (domain.Length > 0) node.Domain = domain;
            if (password.Length > 0) node.Password = password;
        }

        // ----- Connexions -----

        private static ConnectionInfo BuildConnection(Dictionary<string, string> row, string name,
            ImportResult result)
        {
            string type = Get(row, "ConnectionType").Trim();
            ProtocolType protocol = MapProtocol(type, result);

            ConnectionInfo connection = new ConnectionInfo
            {
                Name = name.Length == 0 ? Get(row, "Host").Trim() : name,
                Protocol = protocol
            };

            string host = Get(row, "Host").Trim();
            if (host.Length == 0)
            {
                // Lignes « web » : l'URL est parfois portée par WebUrl/URL.
                string web = Get(row, "WebUrl").Trim();
                if (web.Length == 0) web = Get(row, "URL").Trim();
                host = web;
            }
            connection.Hostname = host;

            connection.Port = ParsePort(Get(row, "Port"), protocol, result);
            connection.Username = Get(row, "CredentialUserName").Trim();
            connection.Domain = Get(row, "CredentialDomain").Trim();
            connection.Password = Get(row, "CredentialPassword");
            ApplyDescription(connection, Get(row, "Description"));
            return connection;
        }

        private static int ParsePort(string raw, ProtocolType protocol, ImportResult result)
        {
            raw = raw.Trim();
            if (raw.Length == 0) return DefaultPort(protocol);
            if (int.TryParse(raw, NumberStyles.Integer, CultureInfo.InvariantCulture, out int port) &&
                port > 0 && port <= 65535)
                return port;

            result.Warnings.Add($"Port « {raw} » illisible — valeur par défaut du protocole utilisée.");
            return DefaultPort(protocol);
        }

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

        /// <summary>Traduit le libellé de type (RDM/mRemoteNG) en ProtocolType.</summary>
        private static ProtocolType MapProtocol(string type, ImportResult result)
        {
            string t = type.ToLowerInvariant();
            if (t.Contains("rdp") || t.Contains("remote desktop")) return ProtocolType.RDP;
            if (t.Contains("ssh1") || t.Contains("ssh v1")) return ProtocolType.SSH1;
            if (t.Contains("ssh")) return ProtocolType.SSH2;
            if (t.Contains("telnet")) return ProtocolType.Telnet;
            if (t.Contains("rlogin")) return ProtocolType.Rlogin;
            if (t.Contains("raw")) return ProtocolType.RAW;
            if (t.Contains("https")) return ProtocolType.HTTPS;
            if (t.Contains("http") || t.Contains("web") || t.Contains("ilo")) return ProtocolType.HTTP;
            if (t.Contains("vnc")) return ProtocolType.VNC;
            if (t.Contains("ard") || t.Contains("apple")) return ProtocolType.ARD;
            if (t.Contains("powershell")) return ProtocolType.PowerShell;
            if (t.Contains("wsl")) return ProtocolType.WSL;

            if (type.Length == 0) return ProtocolType.RDP;
            result.Warnings.Add($"Type « {type} » inconnu — RDP utilisé par défaut.");
            return ProtocolType.RDP;
        }

        // ----- Lecture CSV (guillemets RFC 4180, séparateur virgule) -----

        private static string Get(Dictionary<string, string> row, string column) =>
            row.TryGetValue(column, out string value) ? value ?? string.Empty : string.Empty;

        /// <summary>Parse le CSV en lignes dictionnaires (en-têtes normalisées).</summary>
        internal static List<Dictionary<string, string>> ParseCsv(string content)
        {
            List<List<string>> records = SplitRecords(content ?? string.Empty);
            List<Dictionary<string, string>> rows = new List<Dictionary<string, string>>();
            if (records.Count == 0) return rows;

            List<string> header = records[0];
            List<string> columns = header.Select(h =>
            {
                string key = h.Trim().Trim('\uFEFF');
                return HeaderAliases.TryGetValue(key, out string canonical) ? canonical : key;
            }).ToList();

            for (int i = 1; i < records.Count; i++)
            {
                List<string> record = records[i];
                if (record.Count == 1 && record[0].Trim().Length == 0) continue;

                Dictionary<string, string> row = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                for (int c = 0; c < columns.Count && c < record.Count; c++)
                    row[columns[c]] = record[c];
                rows.Add(row);
            }

            return rows;
        }

        private static List<List<string>> SplitRecords(string content)
        {
            List<List<string>> records = new List<List<string>>();
            List<string> record = new List<string>();
            StringBuilder field = new StringBuilder();
            bool inQuotes = false;

            for (int i = 0; i < content.Length; i++)
            {
                char ch = content[i];
                if (inQuotes)
                {
                    if (ch == '"')
                    {
                        if (i + 1 < content.Length && content[i + 1] == '"')
                        {
                            field.Append('"');
                            i++;
                        }
                        else
                        {
                            inQuotes = false;
                        }
                    }
                    else
                    {
                        field.Append(ch);
                    }
                    continue;
                }

                switch (ch)
                {
                    case '"':
                        inQuotes = true;
                        break;
                    case ',':
                        record.Add(field.ToString());
                        field.Clear();
                        break;
                    case '\r':
                        if (i + 1 < content.Length && content[i + 1] == '\n') i++;
                        goto case '\n';
                    case '\n':
                        record.Add(field.ToString());
                        field.Clear();
                        records.Add(record);
                        record = new List<string>();
                        break;
                    default:
                        field.Append(ch);
                        break;
                }
            }

            if (field.Length > 0 || record.Count > 0)
            {
                record.Add(field.ToString());
                records.Add(record);
            }

            return records;
        }
    }
}
