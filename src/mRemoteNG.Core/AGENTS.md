# AGENTS.md — src/mRemoteNG.Core (noyau amont)

Portage du noyau mRemoteNG v1.78.2-dev (`upstream/` non versionné). Objectif :
rester **compatible fichier** avec mRemoteNG tout en gardant un diff minimal sur le
code amont. Ici, on privilégie la stabilité à l'élégance.

## Invariants

- Sérialisation `confCons.xml` v2.5–v2.9 (clair ou chiffré par mot de passe maître) :
  jamais de changement de format sans migration + test de non-régression.
- Les tests xunit (36) sont le filet de sécurité : tout passage ici les exécute.
- `CA1416` est silencié par les shims portables (`Shims/`) — ne pas « corriger » les
  attributs `[SupportedOSPlatform("windows")]` de l'amont.
- Les attributs de propriétés (`LocalizedDisplayName`…) pointent vers `Language` :
  ne jamais renommer de clé de ressource sans ajuster `Language.Designer.cs`.

## Modifications autorisées

- Diff minimal et justifié dans le message de commit (ex. une valeur par défaut de
  `Settings` pour supprimer une icône mRemote devenue automatique).
- Tout ajout de fonctionnalité portable (ex. `CsvConnectionsImporter`) vit ici avec
  ses tests, sans dépendance UI.
- Interdit : réécrire du style amont, renommer des types publics, casser les shims.

## Piège historique

`Language/*.resx` : les satellites culturels doivent garder le nommage **par défaut**
du SDK (`BaseName.<culture>.resources` dans `fr/mRemoteNG.Core.resources.dll`) — un
`LogicalName` personnalisé casse la résolution des libellés (repli anglais silencieux).
Vérification : `tests/mRemoteNG.Core.Tests/LanguageResourcesTests.cs`.
