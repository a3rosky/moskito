# Workspace Rust

L'application livrée est un workspace Cargo à la racine du dépôt. La vue d'ensemble
est dans [`architecture.md`](architecture.md) ; le code .NET (`src/`, `tests/`) sert
de référence de compatibilité.

## Crates

| Crate | Rôle |
|---|---|
| `moskito-app` | Binaire `Moskito` : serveur local et fenêtre native (ou navigateur) |
| `moskito-webui` | Interface livrée : serveur local, API et page web embarquée |
| `moskito-core` | Modèle, héritage, `confCons.xml`, coffre, import CSV |
| `moskito-net` | Sessions SSH (russh), Telnet, SFTP et tunnels |
| `moskito-rdp` | Client RDP (IronRDP) |
| `moskito-terminal` | Émulateur de terminal VT100/xterm |
| `moskito-sync` | Synchro par dossier partagé ou serveur, chiffrée côté client |
| `moskito-tools` | Coffre Bitwarden et lanceurs d'outils (non utilisés par l'application) |

Les tests n'ont besoin d'aucun serveur extérieur : ils s'appuient sur des fixtures
fictives et, pour le réseau, sur la boucle locale.

```sh
cargo build --release -p moskito-app
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings   # 0 avertissement
```

`Moskito --self-test` contrôle la logique sans ouvrir de fenêtre, et `Moskito --serve`
démarre le serveur seul en affichant son adresse.

## Compatibilité de format (invariant)

La compatibilité fichier avec mRemoteNG/Moskito .NET est **bit à bit au sens du
format** : même schéma d'attributs, mêmes valeurs de champs, mêmes algorithmes
(chiffrement aléatoire par sel/nonce : les octets chiffrés diffèrent d'une
sauvegarde à l'autre, les deux écritures sont lisibles dans les deux sens).

### `confCons.xml` v2.6+ (AES-GCM)

Reproduction exacte de `AeadCryptographyProvider` (schéma « Modern Encryption
of a String ») :

```
sortie = base64( sel(16) ‖ nonce(16) ‖ chiffré ‖ tag(16) )
clé    = PBKDF2-HMAC-SHA1( octets_mdp(mot_de_passe), sel, KdfIterations ) → 32 octets
AAD    = sel
```

Détails de compatibilité critiques :

- **nonce 16 octets** (et non 96 bits) — `AesGcm<Aes256, U16>` côté Rust,
  `GcmBlockCipher(new AesEngine())` côté BouncyCastle ;
- **PBKDF2-HMAC-SHA1** (le générateur BouncyCastle par défaut utilise SHA-1) ;
- **octets du mot de passe** = `Pkcs5PasswordToBytes` : l'octet faible de chaque
  unité UTF-16 (et non l'UTF-8) — identique à l'UTF-8 pour l'ASCII, implémenté
  tel quel dans `crypto::octets_mdp_bouncycastle` ;
- attribut `Protected` : `ThisIsProtected` / `ThisIsNotProtected` chiffrés ;
- `FullFileEncryption` : le corps XML entier est remplacé par un blob AES-GCM.

### `confCons.xml` v2.5 (legacy)

`LegacyRijndaelCryptographyProvider` : `base64( IV(16) ‖ AES-128-CBC(MD5(UTF-8
du mot de passe), IV, texte) )`, padding PKCS#7. Utilisé pour les champs et
l'authentification des fichiers ≤ v2.5.

### Ancien coffre `vault.enc` (repris à la création de `moskito.dat`)

Identique à `VaultService` : JSON Newtonsoft compact
(`[{"Name":…,"Username":…,"Domain":…,"Password":…,"Description":…}]`) chiffré
avec le format AES-GCM ci-dessus (1000 itérations), stocké en base64.

### Écriture `confCons.xml`

Le writer produit le format **v2.9** (celui qu'écrit aujourd'hui
`XmlConnectionSerializerFactory`) : élément racine `<mrng:Connections
xmlns:mrng="http://mremoteng.org">`, attributs dans l'ordre exact du
sérialiseur .NET, booléens en minuscules, noms de membres d'énumération, nœuds
vides auto-fermés ` />`, indentation 4 espaces. Les valeurs écrites sont les
**valeurs effectives** (héritage résolu), comme les getters .NET utilisés par le
sérialiseur. Les drapeaux `Inherit…` actifs sont écrits `true` (seuls les
actifs, règle 2.8/2.9).

Écarts assumés (documentés, sans impact pour le .NET) :

- `MoskitoCredential` est conservé à la réécriture (le .NET le perd) ;
- les attributs inconnus du modèle sont repris tels quels (`extra`) ;
- seuls AES + GCM sont implémentés : un fichier déclarant Twofish/Serpent ou
  CCM/EAX est refusé avec l'erreur `ChiffrementNonPriseEnCharge` ;
- les versions < 2.5 sont refusées (`VersionNonPriseEnCharge`).

## Compatibilité mesurée avec le code .NET

Vérifié par les tests de `crates/moskito-core/tests/` (fixtures **fictives**
uniquement, valeurs de démonstration du projet) :

| Vérification | Test | Résultat |
|---|---|---|
| Lecture d'un XML écrit par Moskito .NET (v2.9 clair) | `lit_le_fichier_clair_v29_produit_par_dotnet` | ✅ |
| Lecture d'un XML écrit par .NET, chiffré par mot de passe maître | `lit_le_fichier_chiffre_v29_produit_par_dotnet` | ✅ |
| Lecture d'un XML .NET en chiffrement fichier complet | `lit_le_fichier_chiffrement_complet_v29_produit_par_dotnet` | ✅ |
| Lecture des fixtures historiques .NET (v2.5 legacy, v2.6, v2.6 fullenc) | `lit_la_fixture_*` | ✅ |
| Écriture Rust **identique octet à octet** à l'écriture .NET (valeurs chiffrées neutralisées) | `ecriture_rust_identique_au_dotnet_en_clair/_en_chiffre` | ✅ |
| Aller-retour Rust (clair, chiffré, fichier complet) | `aller_retour_*` | ✅ |
| Héritage dossier → connexion (résolution des valeurs) | `heritage_*` | ✅ |
| Coffre écrit par .NET lu en Rust / format JSON identique | `lit_le_coffre_produit_par_dotnet`, `format_json_identique_au_dotnet` | ✅ |
| Vecteurs crypto figés produits par mRemoteNG (legacy + GCM) | `vecteur_legacy_produit_par_mremoteng`, `vecteur_aead_produit_par_mremoteng` | ✅ |
| Mauvais mot de passe maître → erreur | `refuse_un_mauvais_mot_de_passe` + variantes | ✅ |
| Import CSV (dossiers imbriqués, domaine, URL web, ports par défaut, UTF-8/1252) | `importe_la_fixture_de_reference`, … | ✅ |

Sens inverse (fichier **écrit par le Rust**, relu par le désérialiseur .NET) :
vérifié avec un bâti .NET hors dépôt (`XmlConnectionsDeserializer`) sur la
sortie de `examples/ecrire_demo` — `DESERIALIZE=OK`, structure et mots de passe
identiques.
