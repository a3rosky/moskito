---
name: Anonymisation
description: Règles et audit d'anonymisation systématique du dépôt Moskito — à appliquer avant toute publication, capture d'écran, fixture, commit, release ou modification de la page GitHub. Déclenché dès qu'une donnée réelle (identifiant, client, machine, IP, chemin) risque d'apparaître.
---

## Règle d'or

Aucune donnée réelle dans le dépôt ni sur GitHub : identifiants, mots de passe,
noms de clients, noms de machines, adresses IP, chemins utilisateurs, résolutions
d'écran. Même par coïncidence : une fixture ne doit jamais ressembler à une vraie
donnée (rejeter toute valeur « plausible » au profit du démo explicite).

## Valeurs de démonstration autorisées

- Nœuds d'arbre : `Exemples`, `SSH local`, `SSH distant`, `Telnet local`, `RDP local`
- Identifiants : `user-demo` / `demo.example` / `D3mo-P@ss` (et variantes `D3mo-P@ss!`)
- Hôtes : `127.0.0.1`, `10.0.0.x` (RFC 5737 : `192.0.2.x`, `198.51.100.x`)
- Chemins affichés à l'écran : abrégés en `~` (`PathDisplay.Shorten`)
- Noms de domaine d'exemple : `MONDOMAINE`, `demo.example`

## Avant chaque publication

1. **Captures** : filtrer l'arbre sur un nom générique (champ de recherche), ne
   sélectionner que des nœuds de démo, vérifier la barre d'état (chemin en « ~ »,
   aucun nom d'utilisateur). Contrôler chaque PNG ajouté **visuellement**.
2. **Fixtures/tests** : uniquement les valeurs autorisées ci-dessus.
3. **Fichiers OpenCode et d'instructions** : `AGENTS.md` (racine et imbriqués),
   `.opencode/commands/`, `.opencode/skills/`, `opencode.jsonc`, prompts et notes
   de session — tout y est **versionné et donc publié** : aucun identifiant de
   machine, compte, chemin utilisateur, jeton ou mot de passe, même en exemple.
   Les accès réels vivent uniquement dans un fichier local gitignoré.
4. **Messages de commit** : aucun identifiant — les sujets deviennent les titres
   des runs CI sur GitHub, les corps restent lisibles publiquement.
5. **Surfaces GitHub** : description du dépôt, notes et titres de release, noms
   d'artefacts. Les anciens runs CI conservent leurs anciens titres : les supprimer
   (`gh run list` puis `gh run delete <id>`) après toute réécriture de messages.
6. **Audit d'historique complet** :

```sh
# 1) Contenu de tous les commits (arbres + messages) — doit être vide :
git rev-list --all | while read c; do
  git grep -l -iE "<MOTIFS-INTERDITS>" $c -- . 2>/dev/null
done | sort -u
# 2) Vérifier aussi les faux positifs : un mot courant (ex. « administrateur »
#    dans une phrase) n'est pas une fuite — qualifier chaque match.
```

`<MOTIFS-INTERDITS>` = à construire à partir de ce qui ne doit jamais apparaître
(identifiant de la machine de test, identifiants de comptes, noms de clients,
adresses internes, mots de passe de test). Ne jamais écrire ces motifs sensibles
dans un fichier versionné — les tenir hors dépôt.

## Si une fuite est déjà publiée

1. Backup : `git bundle create backup.bundle --all`
2. Contenu : `git filter-branch -f --tree-filter '<script de remplacement>' -- --all`
   (remplacer les fichiers sensibles — captures par des versions propres, `sed`
   pour le texte)
3. Messages : `git filter-branch -f --msg-filter '<sed>' -- --all`
4. Purge : supprimer `refs/original/*`, `git reflog expire --expire=now --all`,
   `git gc --prune=now`
5. `git push --force` (branches **et** tags), puis supprimer les runs CI et
   mettre à jour description/notes de release.
6. Re-vérifier l'audit ci-dessus côté distant (contenu de `origin/main`).
