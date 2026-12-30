"use strict";
/* Placement des sessions dans les volets de la vue partagée. Aucune fonction
   de ce fichier ne touche à la page : elles sont exécutées telles quelles par
   les tests (tests/partage.rs). */

/* Dispositions : une vue, deux côte à côte ou superposées, trois, quatre. */
function nombreDeVolets(cle) {
  return parseInt(cle, 10) || 1;
}

/**
 * Contenu des `n` volets après un changement. Les sessions déjà placées ne
 * bougent pas, un volet dont la session s'est fermée reste vide (null). La
 * session active prend un volet vide, sinon celui qu'on quitte. `remplir`
 * garnit les volets libres avec les sessions non affichées.
 */
function placer(cases, n, ouvertes, active, precedente, remplir) {
  const r = [];
  for (let i = 0; i < n; i++) r.push(ouvertes.includes(cases[i]) ? cases[i] : null);
  if (active && !r.includes(active)) {
    let rang = r.indexOf(null);
    if (rang < 0) rang = r.indexOf(precedente);
    r[rang >= 0 ? rang : 0] = active;
  }
  if (remplir) {
    for (const s of ouvertes) {
      const libre = r.indexOf(null);
      if (libre < 0) break;
      if (!r.includes(s)) r[libre] = s;
    }
  }
  return r;
}

/** Dépose une session sur un volet ; si elle en occupait un, ils s'échangent. */
function deposer(cases, session, rang) {
  const r = cases.slice();
  const ancien = r.indexOf(session);
  if (ancien >= 0) r[ancien] = r[rang];
  r[rang] = session;
  return r;
}

/** Depuis une vue unique, `session` glissée vers un bord ouvre un second volet. */
function diviser(affichee, session, bord, ouvertes) {
  const autre = affichee !== session ? affichee : ouvertes.find((s) => s !== session) || null;
  const avant = bord === "gauche" || bord === "haut";
  return {
    cle: bord === "haut" || bord === "bas" ? "2v" : "2",
    cases: avant ? [session, autre] : [autre, session],
  };
}

/** Bord visé par le pointeur dans un cadre de `l` × `h` : le quart extérieur. */
function bordVise(x, y, l, h) {
  if (x < 0 || y < 0 || x > l || y > h) return null;
  const distances = [["gauche", x / l], ["droite", 1 - x / l], ["haut", y / h], ["bas", 1 - y / h]];
  distances.sort((a, b) => a[1] - b[1]);
  return distances[0][1] < 0.25 ? distances[0][0] : null;
}

/** Rang d'insertion d'un onglet lâché en `x`, d'après le milieu de chacun. */
function rangInsertion(milieux, x) {
  return milieux.filter((m) => m < x).length;
}

/** `liste` avec `element` déplacé avant celui qui occupait le rang `rang`. */
function deplacer(liste, element, rang) {
  const ancien = liste.indexOf(element);
  const r = liste.filter((e) => e !== element);
  r.splice(rang > ancien ? rang - 1 : rang, 0, element);
  return r;
}

/** Connexion dont « Fichiers » montre les fichiers : celle de la session
    affichée (le volet actif), sinon celle choisie dans l'arbre. */
function cibleFichiers(session, selection, trouver) {
  return session ? trouver(session.idNoeud) || session.noeud : selection;
}

/** Ce que la barre de progression affiche : le texte et la part faite (0 à 100),
    ou null tant que la taille n'est pas connue. */
function suiviTransfert(sens, nom, octets, total, secondes, lisible) {
  const debit = secondes > 0 ? lisible(Math.round(octets / secondes)) + "/s" : "";
  const debut = `${sens} de ${nom} — `;
  if (!total) return { texte: debut + [lisible(octets), debit].filter(Boolean).join(" · "), part: null };
  if (octets >= total) return { texte: debut + "finalisation…", part: 100 };
  const part = Math.floor((100 * octets) / total);
  return { texte: debut + [`${part} % · ${lisible(octets)} sur ${lisible(total)}`, debit].filter(Boolean).join(" · "), part };
}

/** Boutons utilisables d'un volet de la fenêtre « Fichiers ». `partages` : la
    liste des partages Windows, où rien ne se crée ; `droits` : droits réglables. */
function boutonsFichiers({ cote, choix, connecte, parent, partages, droits, transfert }) {
  const ok = !!connecte, ecrit = ok && !partages;
  return {
    parent: ok && !!parent, actualiser: ok, dossier: ecrit, fichier: ecrit,
    modifier: ok && choix === 1, renommer: ecrit && choix === 1, supprimer: ecrit && choix > 0,
    droits: ecrit && cote === "distant" && !!droits && choix > 0,
    copier: ecrit && choix > 0 && !transfert,
  };
}
