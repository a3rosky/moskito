/* =========================================================================
   Moskito — interface web (app.js)
   Gestionnaire de connexions distantes — port web de mRemoteNG.

   Ce script pilote index.html + app.css :
     - arbre des connexions, recherche, menus contextuels ;
     - panneau Propriétés + fenêtre Propriétés avancées (clés `params`) ;
     - onglets de sessions : terminal (VT), bureau distant RDP, page web ;
     - métriques, synchronisation, page Paramètres, fermeture de l'application.

   Aucune dépendance externe : JavaScript vanille, offline-first.
   Si l'API Moskito est injoignable, l'interface bascule en mode démonstration
   avec les données de démo (DATA) : la page reste entièrement utilisable.
   ========================================================================= */
"use strict";

/* ---------------- capture des erreurs (aide au débogage) ---------------- */
window.onerror = function (m, s, l, c) {
  let e = document.getElementById("errbox");
  if (!e) {
    e = document.createElement("div");
    e.id = "errbox";
    e.style.cssText = "position:fixed;top:0;left:0;right:0;background:#c00;color:#fff;" +
      "z-index:99999;font:15px monospace;padding:10px;white-space:pre-wrap;";
    document.body.appendChild(e);
  }
  e.textContent += "ERR L" + l + ":" + c + " " + m + "\n";
  return true;
};

/* ================================ utilitaires ============================ */
const $ = (s, r) => (r || document).querySelector(s);
const $$ = (s, r) => Array.from((r || document).querySelectorAll(s));

/** Échappe le texte inséré dans le HTML (noms provenant du serveur). */
function echapper(t) {
  return String(t == null ? "" : t).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

/** Petit message en bas à droite (ok = vert, sinon orange). */
function toast(msg, ok = true) {
  const t = $("#toast");
  t.textContent = (ok ? "✓ " : "⚠ ") + msg;
  t.classList.toggle("echec", !ok);
  t.classList.add("show");
  clearTimeout(t._h);
  // Un échec reste assez longtemps pour être lu.
  t._h = setTimeout(() => t.classList.remove("show"), ok ? 2200 : 8000);
}

/** « 09:42 » à partir d'une date ISO. */
function heureCourte(iso) {
  const d = new Date(iso);
  return String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
}

/** « auj. 09:42 », « hier 11:27 » ou « 05/12 11:27 ». */
function dateCourte(iso) {
  const d = new Date(iso);
  const now = new Date();
  const memeJour = d.toDateString() === now.toDateString();
  const hier = new Date(now.getTime() - 86400000).toDateString() === d.toDateString();
  if (memeJour) return "auj. " + heureCourte(iso);
  if (hier) return "hier " + heureCourte(iso);
  return String(d.getDate()).padStart(2, "0") + "/" + String(d.getMonth() + 1).padStart(2, "0") + " " + heureCourte(iso);
}

/** Durée lisible depuis un nombre de millisecondes. */
function dureeLisible(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return s + " s";
  const m = Math.floor(s / 60);
  if (m < 60) return m + " min";
  return Math.floor(m / 60) + " h " + (m % 60) + " min";
}

/** Octets par seconde lisible. */
function debitLisible(o) {
  if (o < 1024) return o + " o/s";
  if (o < 1024 * 1024) return (o / 1024).toFixed(1) + " ko/s";
  return (o / (1024 * 1024)).toFixed(1) + " Mo/s";
}

/* ============================ jeton et accès API ========================= */
/** Jeton d'accès passé dans l'URL : index.html?token=... */
const JETON = new URLSearchParams(location.search).get("token") || "";

/** Appel REST vers l'API Moskito (base ''). Lève une erreur en cas d'échec,
    y compris quand le serveur répond `{ ok: false, message }`. */
async function apiAppel(methode, chemin, corps, delai = 8000) {
  const entetes = {};
  if (JETON) entetes["X-Moskito-Token"] = JETON;
  if (corps !== undefined) entetes["Content-Type"] = "application/json";
  const ctrl = new AbortController();
  const minuteur = setTimeout(() => ctrl.abort(), delai);
  try {
    const r = await fetch(chemin, {
      method: methode,
      headers: entetes,
      body: corps !== undefined ? JSON.stringify(corps) : undefined,
      signal: ctrl.signal,
    });
    if (!r.ok) throw new Error("HTTP " + r.status);
    const texte = await r.text();
    const reponse = texte ? JSON.parse(texte) : {};
    if (reponse.ok === false) {
      const refus = new Error(reponse.message || "refusé par l'application");
      refus.reponse = reponse;
      throw refus;
    }
    return reponse;
  } finally {
    clearTimeout(minuteur);
  }
}

/** URL d'un WebSocket, avec le jeton en paramètre. */
function wsUrl(chemin) {
  const base = location.protocol === "https:" ? "wss://" : "ws://";
  return base + location.host + chemin + (JETON ? "?token=" + encodeURIComponent(JETON) : "");
}

/* ========================= données de démonstration ====================== */
/* Utilisées quand l'API est injoignable (aperçus, ouverture directe de
   index.html dans un navigateur). Aucune donnée réelle : démo uniquement. */
const DATA = [
  { folder: "LABO", open: true, items: [
    { proto: "RDP", name: "user-demo", host: "127.0.0.1", port: 3389, user: "user-demo", pass: "motdepasse", domain: "" },
    { proto: "SSH", name: "demo-serveur", host: "demo.example", port: 22, user: "user-demo", pass: "motdepasse", domain: "" },
  ]},
  { folder: "DEMO", open: true, items: [
    { proto: "RDP", name: "user-demo", host: "127.0.0.1", port: 3389, user: "user-demo", pass: "motdepasse", domain: "" },
    { proto: "TELNET", name: "demo-console", host: "demo.example", port: 23, user: "", pass: "", domain: "" },
  ]},
  { folder: "Exemples", open: false, items: [
    { proto: "SSH", name: "demo-labo", host: "demo.example", port: 22, user: "user-demo", pass: "motdepasse", domain: "" },
  ]},
];

/** Options de démonstration (miroir des clés utilisées par la page Paramètres). */
const OPTIONS_DEMO = {
  ReopenTabs: false, MinimizeToTray: false,
  AutoSave: true, AutoSaveInterval: "2 s",
  Theme: "Clair", UiDensity: "Confort", UiFontSize: 13, NeonGlow: true,
  Animations: true, ShowMetricsBar: true,
  CloseTabOnSessionEnd: true, ConfirmCloseActiveSession: true, OpenOnDoubleClick: true,
  OpenBehavior: "Nouvel onglet", ShowTreeHosts: true, ShowTreeBadges: true, ExpandFoldersOnStart: false,
  VaultPath: "",
  RememberCredentials: true, InheritFolderCredentials: true, LockWithSession: true, VaultLockAfter: "Jamais",
  RdpDefaultResolution: "Ajuster à la fenêtre", RdpDefaultColors: "32 bits",
  RdpDynamicResize: true, RdpClipboard: true, RdpAudio: false, RdpClipboard: true, RdpAudio: false,
  SshFont: "DejaVu Sans Mono 13 px", SshPalette: "Vert sur noir", SshKeepAlive: true,
  WebOpenIn: "Onglet intégré",
  SyncMode: "Folder", SyncFolder: "~/Partage/Moskito", SyncSecret: "motdepasse-demo",
  SyncAuto: true, SyncImportOnStart: true, SyncKeepConflictBackup: true,
  SyncCheckFrequency: "Toutes les 30 s",
  BackupOnSave: true, BackupCount: "10 copies", BackupFolder: "~/Config/Backups",
  DebugLog: false, LogLevel: "Information", RedirectLogs: false,
};

/** Construit un arbre de nœuds (format API) à partir des données de démo. */
function demoArbre() {
  let n = 0;
  return {
    id: "demo-racine", nom: "Racine", dossier: true, protocole: "", hote: "", port: 0,
    utilisateur: "", domaine: "", mot_de_passe: "", description: "", deplie: true,
    params: {}, enfants: DATA.map((g, gi) => ({
      id: "demo-dossier-" + gi, nom: g.folder, dossier: true, protocole: "",
      hote: "", port: 0, utilisateur: g.items[0] ? g.items[0].user : "", domaine: "",
      mot_de_passe: "", description: "", deplie: !!g.open, params: {
        "Dossier.Protocole": "RDP", "Dossier.HeriteParent": "true",
        "Dossier.TransmetSousDossiers": "true", "Dossier.TransmetConnexions": "true",
      },
      enfants: g.items.map((it) => ({
        id: "demo-lien-" + (n++), nom: it.name, dossier: false, protocole: it.proto,
        hote: it.host, port: it.port, utilisateur: it.user, domaine: it.domain,
        mot_de_passe: it.pass, description: "", deplie: false, params: {}, enfants: [],
      })),
    })),
  };
}

/* ============================== état global ============================== */
let MODE_DEMO = false;           // vrai si l'API est injoignable
let ETAT = { version: "…", chemin_config: "", arbre: null, options: {} };
let SELECTION = null;            // nœud sélectionné dans l'arbre
let REPRISE = null;              // sélection à retrouver après un verrouillage
let SESSIONS = [];               // onglets ouverts
let ONGLET_ACTIF = -1;
let COMPTEUR_SESSIONS = 0;
let NOEUD_ADV = null;            // nœud édité dans Propriétés avancées

/* ================================ dialogues ============================== */
function ouvrirModal(titre, texte, surOui, surNon) {
  $("#modal-title").textContent = titre;
  $("#modal-text").textContent = texte;
  $("#modal-text").style.whiteSpace = "normal";
  $("#modal-no").style.display = "";
  $("#modal-no").textContent = "Non";
  $("#modal-yes").textContent = "Oui";
  $("#modal").classList.add("open");
  $("#modal-yes").onclick = () => { $("#modal").classList.remove("open"); if (surOui) surOui(); };
  $("#modal-no").onclick = () => { $("#modal").classList.remove("open"); if (surNon) surNon(); };
}

/** Boîte d'information : un seul bouton « Fermer ». */
function ouvrirInfo(titre, texte) {
  $("#modal-title").textContent = titre;
  $("#modal-text").textContent = texte;
  $("#modal-text").style.whiteSpace = "pre-line";
  $("#modal-no").style.display = "none";
  $("#modal-yes").textContent = "Fermer";
  $("#modal").classList.add("open");
  $("#modal-yes").onclick = () => $("#modal").classList.remove("open");
}

/** Confirmation → Promise<bool>. */
function confirmer(titre, texte) {
  return new Promise((res) => ouvrirModal(titre, texte, () => res(true), () => res(false)));
}

/** Saisie d'une ligne de texte → Promise<string|null> (null = annulé). */
function demander(titre, texte, defaut, type) {
  return new Promise((res) => {
    const boite = $("#modal .box");
    const champ = document.createElement("input");
    champ.className = "inp2";
    champ.type = type || "text";
    champ.value = defaut || "";
    boite.insertBefore(champ, $("#modal .btns"));
    $("#modal-title").textContent = titre;
    $("#modal-text").textContent = texte;
    $("#modal-text").style.whiteSpace = "normal";
    $("#modal-no").style.display = "";
    $("#modal-no").textContent = "Annuler";
    $("#modal-yes").textContent = "OK";
    $("#modal").classList.add("open");
    const fin = (v) => { champ.remove(); $("#modal").classList.remove("open"); res(v); };
    $("#modal-yes").onclick = () => fin(champ.value.trim() || null);
    $("#modal-no").onclick = () => fin(null);
    champ.addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); fin(champ.value.trim() || null); }
      if (e.key === "Escape") { e.preventDefault(); fin(null); }
      e.stopPropagation();
    });
    champ.focus();
    champ.select();
  });
}

/**
 * Formulaire multi-champs dans la modale → Promise<objet|null>.
 *
 * `champs` : [{ nom, label, type ("text"|"number"|"select"), valeur, options }]
 * — un champ « select » dont le nom est `protocole` met à jour le champ
 * `port` (port par défaut du protocole choisi).
 */
function demanderFormulaire(titre, champs, bouton) {
  return new Promise((res) => {
    const boite = $("#modal .box");
    const conteneur = document.createElement("div");
    conteneur.className = "formulaire";
    const entrees = {};
    for (const c of champs) {
      const ligne = document.createElement("label");
      ligne.className = "champ-formulaire" + (c.large ? " large" : "");
      const etiquette = document.createElement("span");
      etiquette.textContent = c.label;
      ligne.appendChild(etiquette);
      let entree;
      if (c.type === "select") {
        entree = document.createElement("select");
        for (const opt of c.options || []) {
          const o = document.createElement("option");
          const valeur = typeof opt === "string" ? opt : opt.valeur;
          o.value = valeur;
          o.textContent = typeof opt === "string" ? opt : opt.libelle;
          if (valeur === c.valeur) o.selected = true;
          entree.appendChild(o);
        }
      } else {
        entree = document.createElement("input");
        entree.type = c.type || "text";
        entree.value = c.valeur || "";
      }
      entree.className = "inp2";
      if (c.type === "number") { entree.min = 1; entree.max = 65535; }
      if (c.indice) entree.placeholder = c.indice;
      entrees[c.nom] = entree;
      ligne.appendChild(entree);
      conteneur.appendChild(ligne);
    }
    boite.insertBefore(conteneur, $("#modal .btns"));
    $("#modal-title").textContent = titre;
    $("#modal-text").textContent = "";
    $("#modal-no").style.display = "";
    $("#modal-no").textContent = "Annuler";
    $("#modal-yes").textContent = bouton || "Créer";
    $("#modal").classList.add("open");

    // Port par défaut suivant le protocole choisi.
    const selProto = entrees["protocole"];
    const champPort = entrees["port"];
    if (selProto && champPort) {
      selProto.addEventListener("change", () => {
        champPort.value = portParDefaut(selProto.value);
      });
    }

    const fin = (v) => {
      conteneur.remove();
      $("#modal").classList.remove("open");
      res(v);
    };
    const collecter = () => {
      const valeurs = {};
      for (const c of champs) {
        const entree = entrees[c.nom];
        let v = c.type === "password" ? entree.value : entree.value.trim();
        if (c.type === "number") v = v ? parseInt(v, 10) : null;
        valeurs[c.nom] = v;
      }
      return valeurs;
    };
    $("#modal-yes").onclick = () => fin(collecter());
    $("#modal-no").onclick = () => fin(null);
    conteneur.addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); fin(collecter()); }
      if (e.key === "Escape") { e.preventDefault(); fin(null); }
      e.stopPropagation();
    });
    const premier = conteneur.querySelector("input, select");
    if (premier) { premier.focus(); if (premier.select) premier.select(); }
  });
}

/** Port par défaut d'un protocole (miroir de `Protocol::default_port`). */
function portParDefaut(protocole) {
  switch ((protocole || "").toUpperCase()) {
    case "RDP": return 3389;
    case "SSH": return 22;
    case "TELNET": return 23;
    default: return 0;
  }
}

/** Types de connexion proposés à la création (miroir de `Protocol`). */
const PROTOCOLES_CREATION = ["RDP", "SSH", "TELNET"];

/** Ferme la première surcouche ouverte (dialogue, fenêtres, menus). */
function fermerSuperpositions() {
  if ($("#modal").classList.contains("open")) { $("#modal-no").click(); return; }
  $("#settings").classList.remove("open");
  fermerIdentifiants();
  fermerAdv();
  fermerMenus();
  $("#sync-panel").classList.remove("open");
}

function uneSuperpositionOuverte() {
  return $("#modal").classList.contains("open") ||
    $("#settings").classList.contains("open") ||
    $("#adv").classList.contains("open") ||
    $("#idents").classList.contains("open") ||
    !!$("#menu .dropdown.open") || $("#ctx").classList.contains("open") ||
    $("#sync-panel").classList.contains("open");
}

/* ================================= menus ================================= */
const MENUS = ["fichier", "session", "edition", "affichage", "aide"];

function fermerMenus() {
  MENUS.forEach((n) => $("#dd-" + n).classList.remove("open"));
  $$("#menu > span").forEach((s) => s.classList.remove("open"));
  $("#ctx").classList.remove("open");
  $("#sync-panel").classList.remove("open");
  fermerListe();
}

function ouvrirMenu(sp) {
  const dd = $("#dd-" + sp.dataset.menu);
  dd.style.left = sp.getBoundingClientRect().left + "px";
  dd.classList.add("open");
  sp.classList.add("open");
}

/* ============================ menu contextuel ============================ */
function ouvrirCtx(x, y, entete, actions) {
  const ctx = $("#ctx");
  ctx.innerHTML = `<div class="hdr">${echapper(entete)}</div>` + actions.map((a) =>
    a.sep ? '<div class="sep"></div>' :
    `<div class="item${a.danger ? " danger" : ""}" data-act="${echapper(a.act)}">${a.label}` +
    (a.racc ? `<span style="margin-left:auto;color:var(--text-3);font-size:10px">${a.racc}</span>` : "") +
    "</div>").join("");
  $$("#ctx .item").forEach((it) => it.addEventListener("click", () => {
    ctx.classList.remove("open");
    executerAction(it.dataset.act, it.dataset.objet);
  }));
  ctx.style.left = Math.min(x, innerWidth - 240) + "px";
  ctx.style.top = Math.min(y, innerHeight - 320) + "px";
  ctx.classList.add("open");
  $("#sync-panel").classList.remove("open");
  setTimeout(() => {
    const dismiss = () => { ctx.classList.remove("open"); document.removeEventListener("click", dismiss); };
    document.addEventListener("click", dismiss);
  }, 0);
}

/** Actions communes d'un nœud de l'arbre (dossier ou connexion). */
function ctxNoeud(e, n) {
  e.preventDefault();
  const commun = [
    { act: "Se connecter", label: "▶ Se connecter", racc: "Entrée" },
    { act: "Ouvrir dans un nouvel onglet", label: "🗔 Ouvrir dans un nouvel onglet" },
    { act: "Propriétés avancées", label: "⚙ Propriétés avancées", racc: "Alt+Entrée" },
    { sep: true },
  ];
  const dossier = [
    { act: "Nouvelle connexion", label: "＋ Nouvelle connexion" },
    { act: "Nouveau dossier", label: "📁 Nouveau dossier" },
    { sep: true },
    { act: "Tout déplier", label: "▾ Tout déplier" },
    { act: "Tout replier", label: "▸ Tout replier" },
    { sep: true },
    { act: "Renommer", label: "✏ Renommer", racc: "F2" },
    { act: "Supprimer", label: "🗑 Supprimer", racc: "Suppr", danger: true },
  ];
  const connexion = [
    { act: "Dupliquer", label: "⧉ Dupliquer" },
    { act: "Renommer", label: "✏ Renommer", racc: "F2" },
    { act: "Déplacer vers le haut", label: "↑ Déplacer vers le haut" },
    { act: "Déplacer vers le bas", label: "↓ Déplacer vers le bas" },
    { sep: true },
    ...(aDesFichiers(n) ? [{ act: "Fichiers de ce nœud", label: "📁 Fichiers…" }] : []),
    { act: "Importer des connexions", label: "📄 Importer des connexions…" },
    { act: "Supprimer", label: "🗑 Supprimer", racc: "Suppr", danger: true },
  ];
  SELECTION = n;
  remplirProps(n);
  rendreArbre($("#search").value);
  ouvrirCtx(e.clientX, e.clientY,
    (n.dossier ? "Dossier" : "Connexion") + " · " + n.nom,
    commun.concat(n.dossier ? dossier : connexion));
}

/* ========================== arbre des connexions ========================= */
function correspond(n, f) {
  return (n.nom || "").toLowerCase().includes(f) ||
    (n.hote || "").toLowerCase().includes(f) ||
    (n.utilisateur || "").toLowerCase().includes(f);
}

function aDescendance(n, f) {
  return (n.enfants || []).some((c) => correspond(c, f) || aDescendance(c, f));
}

function classeBadge(protocole) {
  const p = (protocole || "").toLowerCase();
  if (p === "rdp" || p === "ssh" || p === "telnet") return "b-" + p;
  return "b-defaut";
}

function rendreArbre(filtre) {
  const arbre = $("#tree");
  const defilement = arbre.scrollTop;
  arbre.innerHTML = "";
  const f = (filtre || "").trim().toLowerCase();
  const racine = ETAT.arbre;
  if (!racine) return;
  // Enfants visibles : « est_dernier » se calcule sur eux pour les rails.
  const visibles = (racine.enfants || []).filter((n) => !f || correspond(n, f) || aDescendance(n, f));
  visibles.forEach((n, i) =>
    rendreNoeud(arbre, n, 0, f, [], i + 1 === visibles.length));
  arbre.scrollTop = defilement;
}

/** Déplie ou replie un dossier ; l'état est mémorisé dans le coffre. */
function basculerDossier(n, ouvert) {
  n.deplie = ouvert;
  rendreArbre($("#search").value);
  if (!MODE_DEMO) apiAppel("POST", "/api/arbre/deplier", { id: n.id, ouvert: ouvert }).catch(() => {});
}

/**
 * Lignes de guidage (« rails » pointillés) d'une ligne — miroir de
 * `guidage_colonne` côté egui : `null` = pas de trait, "continu" = rail
 * vertical complet, "dernier" = rail coupé à mi-hauteur (avec connecteur).
 */
function guidageColonne(niveau, profondeur, ancetresDerniers, estDernier) {
  if (niveau >= profondeur) return null;
  if (niveau + 1 === profondeur) return estDernier ? "dernier" : "continu";
  return ancetresDerniers[niveau + 1] ? null : "continu";
}

function rendreNoeud(conteneur, n, profondeur, f, ancetresDerniers, estDernier) {
  const soi = !f || correspond(n, f);
  const desc = f ? aDescendance(n, f) : false;
  if (f && !soi && !desc) return;

  const deplie = f ? true : !!n.deplie;
  const ligne = document.createElement("div");
  ligne.className = "row" + (n === SELECTION ? " sel" : "");
  ligne.dataset.id = n.id;

  // Rails de guidage : un par colonne d'indentation, connecteur compris.
  let rails = "";
  for (let niveau = 0; niveau < profondeur; niveau++) {
    const etat = guidageColonne(niveau, profondeur, ancetresDerniers, estDernier);
    const classe = etat === "dernier" ? "dernier lien" : etat === "continu" ? "lien" : "vide";
    rails += `<i class="rail ${classe}"></i>`;
  }

  if (n.dossier) {
    ligne.innerHTML = rails +
      `<span class="chev">${deplie ? "▾" : "▸"}</span>${ICONE_DOSSIER} ${echapper(n.nom)}`;
    ligne.querySelector(".chev").addEventListener("click", (e) => {
      e.stopPropagation();
      basculerDossier(n, !deplie);
    });
    ligne.addEventListener("dblclick", (e) => {
      if (!e.target.closest(".chev")) basculerDossier(n, !deplie);
    });
  } else {
    ligne.innerHTML = rails +
      `<span class="badge ${classeBadge(n.protocole)}">${echapper(n.protocole || "?")}</span> ` +
      `${echapper(n.nom)} <span class="host">${echapper(n.hote || "")}</span>`;
    ligne.addEventListener("dblclick", () => {
      if (reglageActif("OpenOnDoubleClick", true)) ouvrirSession(n, false, false);
    });
    ligne.addEventListener("click", () => {
      if (!reglageActif("OpenOnDoubleClick", true) && !GLISSEMENT) ouvrirSession(n, false, false);
    });
  }
  ligne.addEventListener("click", () => {
    SELECTION = n;
    // Pas de re-rendu ici : il détruirait l'élément pendant un double-clic.
    // On bascule seulement la sélection visuelle.
    $$("#tree .row").forEach((x) => x.classList.remove("sel"));
    ligne.classList.add("sel");
    remplirProps(n);
  });
  ligne.addEventListener("mousedown", (e) => amorcerGlissement(e, n, ligne));
  ligne.addEventListener("contextmenu", (e) => ctxNoeud(e, n));
  conteneur.appendChild(ligne);

  if (deplie || (f && desc)) {
    const enfants = (n.enfants || []).filter((c) => !f || correspond(c, f) || aDescendance(c, f));
    const ancetres = ancetresDerniers.concat([estDernier]);
    enfants.forEach((c, i) =>
      rendreNoeud(conteneur, c, profondeur + 1, f, ancetres, i + 1 === enfants.length));
  }
}

/* ------------------------- glisser-déposer ------------------------------- */
/* Suivi à la souris plutôt que l'API « drag and drop » du navigateur : celle-ci
   est interceptée par la fenêtre native sous Windows. */
const SEUIL_GLISSEMENT = 5;        // px avant de quitter le simple clic
const DELAI_DEPLIAGE = 600;        // ms de survol avant d'ouvrir un dossier fermé
let GLISSEMENT = null;

function contient(n, id) {
  return n.id === id || (n.enfants || []).some((c) => contient(c, id));
}

function amorcerGlissement(e, n, ligne) {
  if (e.button !== 0 || e.target.closest(".chev")) return;
  const g = { n: n, ligne: ligne, x0: e.clientX, y0: e.clientY, y: e.clientY,
    actif: false, cible: null, survol: null };
  GLISSEMENT = g;
  const bouger = (ev) => {
    g.x = ev.clientX;
    g.y = ev.clientY;
    if (!g.actif) {
      if (Math.hypot(g.x - g.x0, g.y - g.y0) < SEUIL_GLISSEMENT) return;
      g.actif = true;
      g.fantome = document.createElement("div");
      g.fantome.className = "fantome";
      g.fantome.textContent = (n.dossier ? "📁 " : "") + n.nom;
      document.body.appendChild(g.fantome);
      document.body.classList.add("glissement");
      ligne.classList.add("glisse");
      g.defil = setInterval(() => defilerPendantGlissement(g), 30);
    }
    ev.preventDefault();
    g.fantome.style.left = g.x + 14 + "px";
    g.fantome.style.top = g.y + 10 + "px";
    viserCible(g);
  };
  const terminer = (deposer) => {
    window.removeEventListener("mousemove", bouger);
    window.removeEventListener("mouseup", lacher);
    window.removeEventListener("keydown", annuler, true);
    window.removeEventListener("blur", abandon);
    clearInterval(g.defil);
    clearTimeout(g.minuteurDepli);
    if (g.fantome) g.fantome.remove();
    document.body.classList.remove("glissement", "interdit");
    marquerCible(null);
    $$("#tree .glisse").forEach((l) => l.classList.remove("glisse"));
    GLISSEMENT = null;
    if (deposer && g.actif && g.cible) deposerNoeud(n, g.cible);
  };
  const lacher = () => terminer(true);
  const abandon = () => terminer(false);
  const annuler = (ev) => {
    if (ev.key !== "Escape" || !g.actif) return;
    ev.preventDefault();
    ev.stopPropagation();
    terminer(false);
  };
  window.addEventListener("mousemove", bouger);
  window.addEventListener("mouseup", lacher);
  window.addEventListener("keydown", annuler, true);
  window.addEventListener("blur", abandon);
}

/** Fait défiler l'arbre quand le pointeur approche d'un bord. */
function defilerPendantGlissement(g) {
  const arbre = $("#tree");
  const r = arbre.getBoundingClientRect();
  const avant = arbre.scrollTop;
  if (g.y > r.top - 20 && g.y < r.top + 26) arbre.scrollTop -= 9;
  else if (g.y > r.bottom - 26 && g.y < r.bottom + 6) arbre.scrollTop += 9;
  if (arbre.scrollTop !== avant) viserCible(g);
}

function marquerCible(el, classe) {
  $$(".cible-dedans, .cible-avant, .cible-apres").forEach((x) =>
    x.classList.remove("cible-dedans", "cible-avant", "cible-apres"));
  if (el) el.classList.add(classe);
}

/** Détermine où tomberait l'élément : { parent, avant } ou null. */
function viserCible(g) {
  const sous = document.elementFromPoint(g.x, g.y);
  const ligne = sous && sous.closest("#tree .row");
  g.cible = null;
  let marque = null, classe = "cible-dedans", survol = null;

  if (sous && (sous.closest("#depot-racine") || (!ligne && sous.closest("#tree")))) {
    marque = $("#depot-racine");
    g.cible = { parent: ETAT.arbre, avant: null };
  } else if (ligne) {
    const n = trouverNoeud(ligne.dataset.id);
    if (n && !contient(g.n, n.id)) {
      const r = ligne.getBoundingClientRect();
      const part = (g.y - r.top) / r.height;
      // Dossier : le milieu dépose dedans, les bords à côté. Connexion : à
      // côté. Pendant une recherche, l'ordre affiché est partiel : on dépose
      // seulement dans les dossiers.
      const filtre = !!$("#search").value.trim();
      const bord = n.dossier ? 0.25 : 0.5;
      if (n.dossier && (filtre || (part > bord && part < 1 - bord))) {
        marque = ligne;
        survol = n;
        g.cible = { parent: n, avant: null };
      } else if (!filtre) {
        const parent = trouverParent(n.id);
        // Sous un dossier ouvert, « après » signifie : premier de son contenu.
        if (part > 0.5 && n.dossier && n.deplie && (n.enfants || []).length) {
          g.cible = { parent: n, avant: suivantHors(n.enfants, 0, g.n) };
        } else {
          const i = parent.enfants.indexOf(n) + (part > 0.5 ? 1 : 0);
          g.cible = { parent: parent, avant: suivantHors(parent.enfants, i, g.n) };
        }
        marque = ligne;
        classe = part > 0.5 ? "cible-apres" : "cible-avant";
      }
    }
  }
  marquerCible(marque, classe);
  document.body.classList.toggle("interdit", !g.cible);

  if (survol !== g.survol) {
    g.survol = survol;
    clearTimeout(g.minuteurDepli);
    if (survol && !survol.deplie && (survol.enfants || []).length) {
      g.minuteurDepli = setTimeout(() => {
        basculerDossier(survol, true);
        const source = $$("#tree .row").find((l) => l.dataset.id === g.n.id);
        if (source) source.classList.add("glisse");
        viserCible(g);
      }, DELAI_DEPLIAGE);
    }
  }
}

/** Premier élément à partir de `i` qui n'est pas l'élément déplacé. */
function suivantHors(liste, i, deplace) {
  return liste.slice(i).find((c) => c !== deplace) || null;
}

/** Applique le dépôt (affichage immédiat, annulé si le serveur refuse). */
async function deposerNoeud(n, cible) {
  const origine = trouverParent(n.id);
  if (!origine) return;
  const rang = origine.enfants.indexOf(n);
  const suivant = origine.enfants[rang + 1] || null;
  if (origine === cible.parent && suivant === cible.avant) return;   // même place

  const placer = (parent, avant) => {
    const actuel = trouverParent(n.id);
    if (actuel) actuel.enfants.splice(actuel.enfants.indexOf(n), 1);
    parent.enfants = parent.enfants || [];
    const i = avant ? parent.enfants.indexOf(avant) : -1;
    parent.enfants.splice(i < 0 ? parent.enfants.length : i, 0, n);
    rendreArbre($("#search").value);
  };
  SELECTION = n;
  placer(cible.parent, cible.avant);
  remplirProps(n);
  if (!MODE_DEMO) {
    try {
      await apiAppel("POST", "/api/arbre/deposer", {
        id: n.id, parent_id: cible.parent.id, avant_id: cible.avant ? cible.avant.id : null,
      });
    } catch (err) {
      placer(origine, suivant);
      toast("Déplacement impossible : " + err.message, false);
      return;
    }
  }
  if (origine !== cible.parent) {
    toast("« " + n.nom + " » déplacé " +
      (cible.parent === ETAT.arbre ? "à la racine" : "dans « " + cible.parent.nom + " »"));
  }
}

/** Premier nœud non dossier (éventuellement d'un protocole donné). */
function premiereConnexion(racine, protocole) {
  const pile = (racine.enfants || []).slice();
  while (pile.length) {
    const n = pile.shift();
    if (!n.dossier && (!protocole || (n.protocole || "").toUpperCase() === protocole)) return n;
    if (n.dossier) pile.unshift.apply(pile, n.enfants || []);
  }
  return null;
}

function trouverNoeud(id, n) {
  if (!n && RAPIDES.has(id)) return RAPIDES.get(id);
  const racine = n || ETAT.arbre;
  if (!racine) return null;
  if (racine.id === id) return racine;
  for (const c of racine.enfants || []) {
    const t = trouverNoeud(id, c);
    if (t) return t;
  }
  return null;
}

/** Dossier qui contient directement le nœud `id`. */
function trouverParent(id, n) {
  const dossier = n || ETAT.arbre;
  if (!dossier) return null;
  for (const c of dossier.enfants || []) {
    if (c.id === id) return dossier;
    const t = trouverParent(id, c);
    if (t) return t;
  }
  return null;
}

/* ============================ panneau Propriétés ========================= */
function remplirProps(n) {
  SELECTION = n;
  $("#prop-title").textContent = n.nom;
  $("#f-name").value = n.nom;
  const type = $("#f-proto");
  type.closest(".field").style.display = n.dossier || n === ETAT.arbre ? "none" : "";
  // Un protocole rare (Rlogin…) reste visible sans figurer dans la liste.
  const types = PROTOCOLES_CREATION.includes(n.protocole) || n.dossier
    ? PROTOCOLES_CREATION : PROTOCOLES_CREATION.concat(n.protocole);
  type.innerHTML = types.map((t) => `<option>${echapper(t)}</option>`).join("");
  type.value = n.protocole || "RDP";
  $("#f-host").value = n.hote || "";
  $("#f-port").value = n.port || "";
  $("#f-user").value = n.utilisateur || "";
  $("#f-pass").value = n.mot_de_passe || "";
  $("#f-domain").value = n.domaine || "";
  remplirChoixIdentifiant(n);
  marquerModifie(false);
  majMetriques();
}

/** Enregistrer et Annuler ne ressortent que s'il y a quelque chose à faire. */
function marquerModifie(oui) {
  $(".props-actions").classList.toggle("inchange", !oui);
}

/** Corps JSON de PUT /api/noeud à partir d'un nœud. */
function corpsNoeud(n) {
  const port = parseInt(n.port, 10);
  return {
    id: n.id,
    nom: n.nom,
    hote: n.hote || "",
    port: isNaN(port) ? 0 : port,
    utilisateur: n.utilisateur || "",
    domaine: n.domaine || "",
    mot_de_passe: n.mot_de_passe || "",
    description: n.description || "",
    protocole: n.protocole || "",
    params: n.params || {},
  };
}

/** PUT /api/noeud. Un identifiant partagé modifié : pour qui ? Faux si annulé. */
async function envoyerNoeud(corps) {
  try {
    await apiAppel("PUT", "/api/noeud", corps);
  } catch (err) {
    if (!err.reponse || err.reponse.action !== "portee") throw err;
    const autres = Number(err.reponse.message);
    const r = await demanderFormulaire(
      "Identifiant partagé avec " + autres + (autres > 1 ? " autres" : " autre"),
      [{ nom: "portee", label: "Appliquer ce changement à", type: "select", valeur: "toutes", large: true,
        options: [{ valeur: "toutes", libelle: "Toutes les connexions qui l'utilisent" },
          { valeur: "cette", libelle: "Cette connexion seulement" }] }], "Appliquer");
    if (!r) return false;
    await apiAppel("PUT", "/api/noeud", Object.assign(corps, { portee: r.portee }));
  }
  return true;
}

/** Bouton ENREGISTRER : propriétés du nœud, puis sauvegarde de la config. */
async function enregistrerProps() {
  const n = SELECTION;
  if (!n) return;
  n.nom = $("#f-name").value;
  if (!n.dossier) n.protocole = $("#f-proto").value;
  n.hote = $("#f-host").value;
  n.port = $("#f-port").value;
  const choix = $("#f-ident").value;
  const autre = choix.toLowerCase() !== String(n.identifiant || "").toLowerCase();
  const bascule = HERITE !== !!n.herite;
  if (!HERITE && !(autre && choix)) {
    n.utilisateur = $("#f-user").value;
    n.mot_de_passe = $("#f-pass").value;
    n.domaine = $("#f-domain").value;
  }
  if (!MODE_DEMO) {
    try {
      const corps = corpsNoeud(n);
      if (bascule) corps.herite = HERITE;
      if (autre && !HERITE) corps.identifiant = choix;
      if (!(await envoyerNoeud(corps))) return;
      await apiAppel("POST", "/api/enregistrer");
      await chargerEtat();
      const relu = trouverNoeud(n.id);
      if (relu) remplirProps(relu);
    } catch (err) {
      toast("Échec de l'enregistrement : " + err.message, false);
      return;
    }
  }
  rendreArbre($("#search").value);
  toast("Modifications enregistrées");
}

/** Bouton RÉINITIALISER : recharge l'état depuis le serveur. */
async function reinitialiserProps() {
  if (!MODE_DEMO) {
    try { await chargerEtat(); } catch (err) {
      toast("Rechargement impossible : " + err.message, false);
      return;
    }
  }
  const retrouve = SELECTION ? trouverNoeud(SELECTION.id) : null;
  remplirProps(retrouve || premiereConnexion(ETAT.arbre) || ETAT.arbre);
  rendreArbre($("#search").value);
  toast("Valeurs du modèle restaurées");
}

/* ======================== propriétés avancées (params) =================== */
/* Chaque contrôle est lié à une clé de `params` (valeurs texte ;
   interrupteurs → "true" / "false", listes et segments → texte affiché). */
function valParam(n, cle, defaut) {
  const v = n && n.params ? n.params[cle] : undefined;
  return v === undefined || v === null || v === "" ? defaut : v;
}

function boolParam(n, cle, defaut) {
  const v = n && n.params ? n.params[cle] : undefined;
  return v === undefined || v === null ? defaut : String(v) === "true";
}

const RESOLUTIONS = ["1024 × 768", "1280 × 800", "1600 × 900", "1920 × 1080", "2560 × 1440"];
const COULEURS = ["15 bits", "16 bits", "24 bits", "32 bits"];
const MODES_PASSERELLE = ["Jamais", "Toujours", "Si nécessaire"];
const AUDIO_RDP = ["Ne pas rediriger", "Rediriger sur le poste"];
const NIVEAUX_SECU = ["NLA — Authentification au niveau réseau", "SSL — Sécurité TLS", "Négociation automatique"];
const AUTH_SERVEUR = ["Accepter sans vérifier", "Accepter et avertir", "Demander", "Refuser si non vérifiable"];
const METHODES_SSH = ["Clé privée", "Mot de passe", "Agent SSH", "Keyboard-interactive"];
const TERM_SSH = ["xterm", "xterm-256color", "vt100", "screen"];
const ENCODAGES = ["UTF-8", "ISO-8859-1", "ISO-8859-15", "ASCII"];
const POLICES = ["DejaVu Sans Mono 12 px", "DejaVu Sans Mono 13 px", "DejaVu Sans Mono 15 px"];
const INTERVALLES = ["10 s", "30 s", "60 s", "120 s"];
const DELAIS = ["5 s", "10 s", "30 s", "60 s"];
const PROTOCOLES_DEFAUT = PROTOCOLES_CREATION;

const A = {
  champ: (cle, val, type) =>
    `<input class="inp2" type="${type || "text"}" value="${echapper(val)}" data-champ="${cle}">`,
  txt: (cle, val) =>
    `<input class="inp2" value="${echapper(val)}" data-param="${cle}">`,
  mdp: (cle, val) =>
    `<input class="inp2" type="password" value="${echapper(val)}" data-param="${cle}">`,
  sel: (cle, val, opts) =>
    `<div class="sel" data-param="${cle}" data-opts="${echapper(opts.join("|"))}">${echapper(val)}<span class="car">▼</span></div>`,
  sw: (cle, on) =>
    `<div class="sw${on ? " on" : ""}" data-sw data-param="${cle}"></div>`,
  seg: (cle, opts, val) =>
    `<div class="seg" data-param="${cle}">` +
    opts.map((o) => `<div${o === val ? ' class="on"' : ""}>${o}</div>`).join("") + "</div>",
  row: (label, desc, ctrl) =>
    `<div class="srow"><div class="lbl"><b>${label}</b>${desc ? `<span>${desc}</span>` : ""}</div>${ctrl}</div>`,
  card: (titre, lignes) =>
    `<div class="card"><div class="ctitle">${titre}</div>${lignes.join("")}</div>`,
};

const SANS_TUNNEL = "Aucun";

/** Noms des connexions SSH pouvant servir de tunnel à `n`. */
function connexionsSsh(n, noeud, noms) {
  noms = noms || [];
  noeud = noeud || ETAT.arbre;
  if (!noeud) return noms;
  if (!noeud.dossier && noeud.id !== n.id && /^SSH/i.test(noeud.protocole || "") && !noeud.nom.includes("|")) {
    noms.push(noeud.nom);
  }
  (noeud.enfants || []).forEach((e) => connexionsSsh(n, e, noms));
  return noms;
}

/** Sections de la fenêtre Propriétés avancées, selon le protocole. */
function sectionsAdv(n) {
  const proto = (n.protocole || "").toUpperCase();
  const gen = [
    A.card("Identifiants de connexion", [
      A.row("Nom", "", A.champ("nom", n.nom)),
      A.row("Hôte / IP", "Adresse du serveur distant", A.champ("hote", n.hote || "")),
      A.row("Port TCP", "", A.champ("port", n.port || "")),
    ]),
    A.card("Identifiants", [
      A.row("Utilisateur", "", A.champ("utilisateur", n.utilisateur || "")),
      A.row("Mot de passe", "Stocké dans le fichier chiffré", A.champ("mot_de_passe", n.mot_de_passe || "", "password")),
      A.row("Domaine", "Hérité du dossier parent si vide", A.champ("domaine", n.domaine || "")),
    ]),
    PROTOCOLES_CREATION.includes(proto) && !n.dossier
      ? A.card("Tunnel SSH", [
          A.row("Passer par la connexion", "La session transite par ce serveur SSH",
            A.sel("Tunnel.Via", valParam(n, "Tunnel.Via", SANS_TUNNEL), [SANS_TUNNEL, ...connexionsSsh(n)])),
        ])
      : "",
  ].join("");

  if (proto === "RDP") {
    return [
      { icone: "⚙", label: "Général", html: gen },
      { icone: "🖥", label: "Affichage", html: [
        A.card("Session", [
          A.row("Mode d'affichage", "Ajuster : suit la taille de l'onglet. Plein écran : fenêtre agrandie, colonne masquée", A.seg("Rdp.Mode", ["Ajuster", "Fenêtre", "Plein écran"], valParam(n, "Rdp.Mode", "Ajuster"))),
          A.row("Résolution", "Utilisée par le mode Fenêtre", A.sel("Rdp.Resolution", valParam(n, "Rdp.Resolution", "1280 × 800"), RESOLUTIONS)),
          A.row("Qualité des couleurs", "Sous 32 bits, le canal graphique n'est pas utilisé", A.sel("Rdp.Couleurs", valParam(n, "Rdp.Couleurs", "32 bits"), COULEURS)),
          A.row("Redimensionnement dynamique", "Change la résolution quand la fenêtre change", A.sw("Rdp.RedimDynamique", boolParam(n, "Rdp.RedimDynamique", true))),
        ]),
      ].join("") },
      { icone: "🌐", label: "Passerelle RDP", html: [
        A.card("Passerelle (RD Gateway)", [
          A.row("Utiliser une passerelle", "Si nécessaire : seulement quand le serveur ne répond pas en direct", A.seg("Rdp.Gw.Mode", MODES_PASSERELLE, valParam(n, "Rdp.Gw.Mode", "Jamais"))),
          A.row("Serveur passerelle", "gateway.demo.example", A.txt("Rdp.Gw.Serveur", valParam(n, "Rdp.Gw.Serveur", ""))),
          A.row("Utiliser les identifiants de connexion", "Réutilise utilisateur / mot de passe", A.sw("Rdp.Gw.Identifiants", boolParam(n, "Rdp.Gw.Identifiants", true))),
          A.row("Utilisateur de la passerelle", "Si différent", A.txt("Rdp.Gw.Utilisateur", valParam(n, "Rdp.Gw.Utilisateur", ""))),
          A.row("Mot de passe de la passerelle", "", A.mdp("Rdp.Gw.MotDePasse", valParam(n, "Rdp.Gw.MotDePasse", ""))),
          A.row("Domaine de la passerelle", "", A.txt("Rdp.Gw.Domaine", valParam(n, "Rdp.Gw.Domaine", ""))),
        ]),
      ].join("") },
      { icone: "⇆", label: "Redirections", html: [
        A.card("Partagé avec le poste distant", [
          A.row("Presse-papiers", "Texte seulement", A.sw("Rdp.Redir.PressePapier", boolParam(n, "Rdp.Redir.PressePapier", reglageActif("RdpClipboard", true)))),
          A.row("Son", "Jouer sur ce poste le son du poste distant", A.sel("Rdp.Audio", valParam(n, "Rdp.Audio", AUDIO_RDP[reglageActif("RdpAudio", false) ? 1 : 0]), AUDIO_RDP)),
          A.row("Imprimante", "L'imprimante par défaut de ce poste", A.sw("Rdp.Redir.Imprimantes", boolParam(n, "Rdp.Redir.Imprimantes", false))),
          A.row("Lecteurs", valParam(n, "Rdp.Redir.Lettres", "") ? "Sous Windows : seulement " + echapper(n.params["Rdp.Redir.Lettres"]) + " (choix du fichier importé)" : "Sous Windows : tous les disques. Sous Linux : votre dossier personnel", A.sw("Rdp.Redir.Lecteurs", boolParam(n, "Rdp.Redir.Lecteurs", false))),
          A.row("Dossier partagé", "Facultatif : ce dossier à la place", A.txt("Rdp.Redir.Dossier", valParam(n, "Rdp.Redir.Dossier", ""))),
          A.row("Ports série", "Depuis un Moskito sous Windows seulement", A.sw("Rdp.Redir.PortsSerie", boolParam(n, "Rdp.Redir.PortsSerie", false))),
        ]),
      ].join("") },
      { icone: "✨", label: "Expérience", html: [
        A.card("Effets demandés au serveur", [
          A.row("Fond d'écran", "", A.sw("Rdp.Exp.Fond", boolParam(n, "Rdp.Exp.Fond", true))),
          A.row("Thèmes visuels", "", A.sw("Rdp.Exp.Themes", boolParam(n, "Rdp.Exp.Themes", true))),
          A.row("Police d'écriture lissée", "", A.sw("Rdp.Exp.Police", boolParam(n, "Rdp.Exp.Police", true))),
          A.row("Composition du bureau", "", A.sw("Rdp.Exp.Composition", boolParam(n, "Rdp.Exp.Composition", false))),
          A.row("Animations des menus", "", A.sw("Rdp.Exp.Animations", boolParam(n, "Rdp.Exp.Animations", false))),
          A.row("Contenu des fenêtres pendant leur déplacement", "", A.sw("Rdp.Exp.Glissement", boolParam(n, "Rdp.Exp.Glissement", false))),
          A.row("Ombre du curseur", "", A.sw("Rdp.Exp.Ombre", boolParam(n, "Rdp.Exp.Ombre", true))),
        ]),
      ].join("") },
      { icone: "🔐", label: "Sécurité", html: [
        A.card("Authentification", [
          A.row("Niveau de sécurité", "", A.sel("Rdp.Secu.Niveau", valParam(n, "Rdp.Secu.Niveau", "Négociation automatique"), NIVEAUX_SECU)),
          A.row("Authentification du serveur", "Vérifier l'identité du serveur distant", A.sel("Rdp.Secu.Serveur", valParam(n, "Rdp.Secu.Serveur", "Demander"), AUTH_SERVEUR)),
        ]),
      ].join("") },
    ];
  }

  if (proto === "SSH") {
    return [
      { icone: "⚙", label: "Général", html: gen },
      { icone: "🔑", label: "Authentification", html: [
        A.card("Méthode d'authentification", [
          A.row("Méthode", "", A.sel("Ssh.Methode", valParam(n, "Ssh.Methode", "Clé privée"), METHODES_SSH)),
          A.row("Fichier de clé privée", "Clé locale du poste", A.txt("Ssh.Clef", valParam(n, "Ssh.Clef", ""))),
          A.row("Passphrase de la clé", "", A.mdp("Ssh.Passphrase", valParam(n, "Ssh.Passphrase", ""))),
          A.row("Agent SSH", "Utiliser l'agent du système (ssh-agent)", A.sw("Ssh.Agent", boolParam(n, "Ssh.Agent", false))),
          A.row("Tenter le mot de passe en second", "Repli si la clé est refusée", A.sw("Ssh.RepliMdp", boolParam(n, "Ssh.RepliMdp", true))),
        ]),
      ].join("") },
      { icone: "🖥", label: "Terminal", html: [
        A.card("Émulation", [
          A.row("Type de terminal", "", A.sel("Ssh.Term", valParam(n, "Ssh.Term", "xterm-256color"), TERM_SSH)),
          A.row("Encodage", "", A.sel("Ssh.Encodage", valParam(n, "Ssh.Encodage", "UTF-8"), ENCODAGES)),
          A.row("Police", "", A.sel("Ssh.Police", valParam(n, "Ssh.Police", OPTIONS.SshFont || "DejaVu Sans Mono 13 px"), POLICES)),
          A.row("Couleurs", "", A.sel("Ssh.Palette", valParam(n, "Ssh.Palette", OPTIONS.SshPalette || "Vert sur noir"), Object.keys(PALETTES))),
          A.row("Lignes d'historique", "Défilement conservé", A.txt("Ssh.Historique", valParam(n, "Ssh.Historique", "5000"))),
          A.row("Curseur clignotant", "", A.sw("Ssh.Curseur", boolParam(n, "Ssh.Curseur", true))),
          A.row("Copier-coller automatique", "Sélection = copie, clic milieu = collage", A.sw("Ssh.CopierColler", boolParam(n, "Ssh.CopierColler", true))),
        ]),
      ].join("") },
      { icone: "🔗", label: "Connexion", html: [
        A.card("Maintien de session", [
          A.row("Keep-alive", "Empêche la coupure par inactivité", A.sw("Ssh.KeepAlive", boolParam(n, "Ssh.KeepAlive", reglageActif("SshKeepAlive", true)))),
          A.row("Intervalle", "", A.sel("Ssh.KeepAliveIntervalle", valParam(n, "Ssh.KeepAliveIntervalle", "30 s"), INTERVALLES)),
          A.row("Délai d'attente", "Abandon de la connexion", A.sel("Ssh.Timeout", valParam(n, "Ssh.Timeout", "10 s"), DELAIS)),
          A.row("Compression", "Utile sur liaison lente", A.sw("Ssh.Compression", boolParam(n, "Ssh.Compression", false))),
          A.row("Commande à l'ouverture", "Exécutée après connexion (optionnel)", A.txt("Ssh.Commande", valParam(n, "Ssh.Commande", ""))),
        ]),
        A.card("Hôte relais (bastion)", [
          A.row("Saut d'hôte", "Se connecter via un serveur intermédiaire", A.sw("Ssh.Bastion", boolParam(n, "Ssh.Bastion", false))),
          A.row("Hôte relais", "Nom d’une connexion SSH ou [utilisateur@]hôte[:port] ; mêmes identifiants", A.txt("Ssh.SautHote", valParam(n, "Ssh.SautHote", ""))),
        ]),
      ].join("") },
      { icone: "⇄", label: "Tunnels", html: [
        A.card("Redirections de ports", [
          A.row("Tunnels locaux", "port local:hôte:port — ex. 8080:127.0.0.1:80, séparés par des virgules", A.txt("Ssh.TunnelsLocaux", valParam(n, "Ssh.TunnelsLocaux", ""))),
          A.row("Tunnels distants", "port sur le serveur:hôte:port — ex. 9090:127.0.0.1:9090", A.txt("Ssh.TunnelsDistants", valParam(n, "Ssh.TunnelsDistants", ""))),
        ]),
      ].join("") },
      { icone: "📁", label: "SFTP", html: [
        A.card("Transfert de fichiers", [
          A.row("Activer SFTP", "", A.sw("Ssh.Sftp", boolParam(n, "Ssh.Sftp", true))),
          A.row("Répertoire par défaut", "Chemin d'ouverture du navigateur", A.txt("Ssh.SftpDossier", valParam(n, "Ssh.SftpDossier", "~/"))),
          A.row("Créer le dossier s'il n'existe pas", "", A.sw("Ssh.SftpCreer", boolParam(n, "Ssh.SftpCreer", false))),
        ]),
      ].join("") },
    ];
  }

  if (n.dossier) {
    return [
      { icone: "⚙", label: "Général", html: [
        A.card("Dossier", [
          A.row("Nom", "", A.champ("nom", n.nom)),
          A.row("Description", "", A.champ("description", n.description || "")),
          A.row("Protocole par défaut", "Appliqué aux nouvelles connexions", A.sel("Dossier.Protocole", valParam(n, "Dossier.Protocole", "RDP"), PROTOCOLES_DEFAUT)),
        ]),
      ].join("") },
      { icone: "🔑", label: "Identifiants", html: [
        A.card("Identifiants du dossier", [
          A.row("Utilisateur", "Transmis aux connexions filles", A.champ("utilisateur", n.utilisateur || "")),
          A.row("Mot de passe", "Stocké dans le fichier chiffré", A.champ("mot_de_passe", n.mot_de_passe || "", "password")),
          A.row("Domaine", "", A.champ("domaine", n.domaine || "")),
        ]),
      ].join("") },
      { icone: "🧬", label: "Héritage", html: [
        A.card("Transmission", [
          A.row("Hériter du dossier parent", "Récupère les identifiants des dossiers parents", A.sw("Dossier.HeriteParent", boolParam(n, "Dossier.HeriteParent", true))),
          A.row("Transmettre aux sous-dossiers", "Héritage multi-niveaux", A.sw("Dossier.TransmetSousDossiers", boolParam(n, "Dossier.TransmetSousDossiers", true))),
          A.row("Transmettre aux connexions", "Sauf valeur définie sur la connexion", A.sw("Dossier.TransmetConnexions", boolParam(n, "Dossier.TransmetConnexions", true))),
        ]),
      ].join("") },
    ];
  }

  // Autres protocoles (TELNET, protocole retiré…) : fiche générale seule.
  return [{ icone: "⚙", label: "Général", html: gen }];
}

/** Lit la valeur d'un contrôle (interrupteur, segment, liste, champ).
    Un segment peut porter `data-valeurs` : la valeur stockée diffère alors
    du texte affiché (ex. SyncMode → Off / Folder / Server). */
function valeurCtrl(el) {
  // Vrai booléen JSON : AppOptions n'accepte pas les chaînes "true"/"false".
  if (el.classList.contains("sw")) return el.classList.contains("on");
  if (el.classList.contains("seg")) {
    const on = el.querySelector("div.on");
    if (!on) return "";
    if (el.dataset.valeurs) {
      const vals = el.dataset.valeurs.split("|");
      const i = Array.from(el.children).indexOf(on);
      if (vals[i] !== undefined) return vals[i];
    }
    return texteFr(on).trim();
  }
  if (el.classList.contains("sel")) return texteFr(el).replace(/▼/g, "").trim();
  return el.value;
}

/** Pose une valeur sur un contrôle. */
function poserValeurCtrl(el, v) {
  if (v === undefined || v === null) return;
  if (el.classList.contains("sw")) el.classList.toggle("on", String(v) === "true");
  else if (el.classList.contains("seg")) {
    let cible = null;
    if (el.dataset.valeurs) {
      const vals = el.dataset.valeurs.split("|");
      const i = vals.indexOf(String(v));
      if (i >= 0) cible = el.children[i];
    }
    if (!cible) {
      cible = Array.from(el.children).find((d) => texteFr(d).trim() === String(v));
    }
    if (cible) {
      Array.from(el.children).forEach((d) => d.classList.remove("on"));
      cible.classList.add("on");
    }
  } else if (el.classList.contains("sel")) el.innerHTML = echapper(String(v)) + '<span class="car">▼</span>';
  else el.value = v;
}

function ouvrirAdv(n) {
  NOEUD_ADV = n;
  const secs = sectionsAdv(n);
  $("#adv-badge").className = "badge " + (n.dossier ? "b-dossier" : classeBadge(n.protocole));
  $("#adv-badge").textContent = n.dossier ? "DOSSIER" : (n.protocole || "RDP");
  $("#adv-title").textContent = "Propriétés avancées — " + n.nom;
  $("#adv-sub").textContent = (n.hote ? n.hote + (n.port ? " · port " + n.port : "") : "dossier") + " · paramètres de la connexion";
  const rail = $("#adv-rail"), main = $("#adv-main");
  rail.innerHTML = secs.map((s, i) =>
    `<div class="adv-item${i === 0 ? " active" : ""}" data-i="${i}"><span>${s.icone}</span> ${s.label}</div>`).join("");
  main.innerHTML = secs.map((s, i) =>
    `<div class="adv-page${i === 0 ? " active" : ""}" data-i="${i}"><div class="set-h">${s.label}</div>${s.html}</div>`).join("");
  $$("#adv-rail .adv-item").forEach((el) => el.addEventListener("click", () => {
    $$("#adv-rail .adv-item").forEach((x) => x.classList.remove("active"));
    el.classList.add("active");
    $$("#adv-main .adv-page").forEach((pg) => pg.classList.toggle("active", pg.dataset.i === el.dataset.i));
    $("#adv-main").scrollTop = 0;
  }));
  // Hérités : ce qu'on taperait ici serait ignoré.
  if (n.herite) {
    for (const champ of $$('#adv [data-champ="utilisateur"], #adv [data-champ="mot_de_passe"], #adv [data-champ="domaine"]')) {
      champ.disabled = true;
      champ.placeholder = champ.title = "Hérité du dossier";
    }
  }
  $("#adv").classList.add("open");
}

function fermerAdv() {
  $("#adv").classList.remove("open");
  NOEUD_ADV = null;
}

/** Applique les champs + les paramètres avancés au nœud (PUT /api/noeud). */
async function appliquerAdv() {
  const n = NOEUD_ADV;
  if (!n) return;
  $$("#adv [data-champ]").forEach((el) => { n[el.dataset.champ] = el.value; });
  n.params = n.params || {};
  // le serveur n'accepte que des textes (les interrupteurs donnent des booléens)
  $$("#adv [data-param]").forEach((el) => { n.params[el.dataset.param] = String(valeurCtrl(el)); });
  if (n.params["Tunnel.Via"] === SANS_TUNNEL) n.params["Tunnel.Via"] = "";
  if (!MODE_DEMO) {
    try {
      if (!(await envoyerNoeud(corpsNoeud(n)))) return;
    } catch (err) { toast("Échec : " + err.message, false); return; }
  }
  const choisi = n === SELECTION;
  fermerAdv();
  if (!MODE_DEMO) await chargerEtat();
  rendreArbre($("#search").value);
  const relu = choisi && (MODE_DEMO ? n : trouverNoeud(n.id));
  if (relu) remplirProps(relu);
  toast("Propriétés avancées appliquées");
}

/* ======================== listes déroulantes stylisées =================== */
function fermerListe() {
  const m = $(".selmenu");
  if (m) m.remove();
}

/** Ouvre la liste d'options d'un contrôle .sel[data-opts]. */
function ouvrirListe(sel) {
  fermerListe();
  const opts = (sel.dataset.opts || "").split("|").filter(Boolean);
  if (!opts.length) return;
  const actuel = valeurCtrl(sel);
  const menu = document.createElement("div");
  menu.className = "selmenu";
  menu.innerHTML = opts.map((o) =>
    `<div class="item${o === actuel ? " on" : ""}">${echapper(o)}</div>`).join("");
  document.body.appendChild(menu);
  const r = sel.getBoundingClientRect();
  menu.style.left = r.left + "px";
  menu.style.top = Math.min(r.bottom + 4, innerHeight - menu.offsetHeight - 8) + "px";
  $$(".selmenu .item").forEach((it) => it.addEventListener("click", (e) => {
    e.stopPropagation();
    sel.innerHTML = echapper(texteFr(it)) + '<span class="car">▼</span>';
    fermerListe();
  }));
  setTimeout(() => {
    const dismiss = () => { fermerListe(); document.removeEventListener("click", dismiss); };
    document.addEventListener("click", dismiss);
  }, 0);
}

/* ============================== sessions ================================= */
/** Type d'onglet selon le protocole. */
function typeSession(protocole) {
  const p = (protocole || "").toUpperCase();
  if (p === "SSH" || p === "TELNET") return "term";
  if (p === "RDP") return "rdp";
  return "";
}

function sessionCourante() {
  return SESSIONS[ONGLET_ACTIF] || null;
}

/** Ouvre un onglet de session pour le nœud (double-clic, menu, Entrée). */
async function ouvrirSession(n, nouvelOnglet, silencieux) {
  if (!n || n.dossier) return;
  if (!nouvelOnglet) {
    const existant = SESSIONS.findIndex((s) => s.idNoeud === n.id);
    if (existant >= 0 && !SESSIONS[existant].terminee) { activerSession(existant); return; }
    if (existant >= 0) retirerOnglet(existant);
  }
  // « Onglet courant » : la nouvelle session prend la place de celle affichée.
  const courante = sessionCourante();
  if (!nouvelOnglet && !silencieux && courante && OPTIONS.OpenBehavior === "Onglet courant") {
    if (!courante.terminee && reglageActif("ConfirmCloseActiveSession", true)) {
      const ok = await confirmer("Remplacer la session",
        `La session « ${courante.nom} » est active. La fermer pour ouvrir « ${n.nom} » ?`);
      if (!ok) return;
    }
    retirerOnglet(SESSIONS.indexOf(courante));
  }

  const s = {
    id: "session-" + (++COMPTEUR_SESSIONS),
    idNoeud: n.id, nom: n.nom, proto: n.protocole || "", hote: n.hote || "",
    port: n.port || "", utilisateur: n.utilisateur || "", noeud: n,
    type: "", session_id: null, ws: null, vue: null, ferme: false,
    ouverte: Date.now(), octets: 0, dernierDebit: 0, term: null, rdp: null,
  };

  if (MODE_DEMO) {
    if (!typeSession(n.protocole)) {
      toast("Le protocole " + n.protocole + " n'est plus pris en charge", false);
      return;
    }
    s.type = (typeSession(n.protocole) === "term") ? "demo-term" : "demo-rdp";
  } else {
    try {
      const rep = await apiAppel("POST", "/api/sessions", { id_noeud: n.id });
      s.session_id = rep.session_id;
      s.type = rep.type || typeSession(n.protocole);
      s.affichage = rep.affichage || {};
    } catch (err) {
      toast("Impossible d'ouvrir la session : " + err.message, false);
      return;
    }
  }

  SESSIONS.push(s);
  construireVue(s);
  activerSession(SESSIONS.length - 1);
  if (!silencieux) toast("Session ouverte : " + n.nom);
}

/** Construit la vue de la session selon son type. */
function construireVue(s) {
  const vue = document.createElement("div");
  vue.className = "view";
  s.vue = vue;
  $("#session").appendChild(vue);

  if (s.type === "term" || s.type === "demo-term") {
    if (s.type === "demo-term") {
      const gabarit = $("#tpl-ssh-demo").content.cloneNode(true);
      const source = gabarit.querySelector(".view");
      while (source.firstChild) vue.appendChild(source.firstChild);
      // l'invite de commande reflète le nœud de démonstration
      $$(".term .p", vue).forEach((el) => {
        el.textContent = (s.utilisateur || "user-demo") + "@" + (s.hote || "demo-serveur");
      });
    } else {
      const term = document.createElement("div");
      term.className = "term term-live";
      const canvas = document.createElement("canvas");
      canvas.className = "term-canvas";
      term.appendChild(canvas);
      vue.appendChild(term);
      initialiserTerminal(s, canvas);
    }
  } else if (s.type === "rdp") {
    const vueRdp = document.createElement("div");
    vueRdp.className = "rdp-view";
    const canvas = document.createElement("canvas");
    canvas.className = "rdp-canvas";
    vueRdp.appendChild(canvas);
    vue.appendChild(vueRdp);
    initialiserRdp(s, canvas);
  } else if (s.type === "demo-rdp") {
    const gabarit = $("#tpl-rdp-demo").content.cloneNode(true);
    const source = gabarit.querySelector(".view");
    while (source.firstChild) vue.appendChild(source.firstChild);
  }
}

function activerSession(i) {
  const precedente = SESSIONS[ONGLET_ACTIF];
  ONGLET_ACTIF = SESSIONS.length ? i : -1;
  disposerVues(precedente);
  $("#view-empty").classList.toggle("active", SESSIONS.length === 0);
  rendreOnglets();
  majMetriques();
  // Les bureaux distants masqués cessent de recevoir des images.
  for (const s of SESSIONS) annoncerVisibilite(s);
  // la vue vient d'être affichée : (re)mesurer les canvas qui étaient masqués
  for (const s of VUES.filter(Boolean)) {
    if (s.term) {
      mesurerTerminal(s);
      dessinerTerminal(s);
      envoyerTailleTerm(s);
    } else if (s.rdp && s.rdp.surRedim) {
      s.rdp.surRedim();
    }
  }
}

function rendreOnglets() {
  const c = $("#tabs");
  c.innerHTML = "";
  SESSIONS.forEach((s, i) => {
    const el = document.createElement("div");
    el.className = "tab" + (i === ONGLET_ACTIF ? " active" : "");
    el.innerHTML = `<span class="badge ${classeBadge(s.proto)}">${echapper(s.proto || "?")}</span> ` +
      `<span translate="no">${echapper(s.nom)}</span> <span class="x">✕</span>`;
    el.addEventListener("click", (e) => {
      if (e.target.classList.contains("x")) return;
      activerSession(i);
    });
    el.querySelector(".x").addEventListener("click", (e) => {
      e.stopPropagation();
      demanderFermeture(i);
    });
    if (s.terminee) el.classList.add("terminee");
    rendreGlissable(el, s);
    c.appendChild(el);
  });
  cacherBulle();
  if (SESSIONS.length) c.appendChild(boutonsVues());
  // L'onglet de la session affichée reste en vue, à gauche des boutons collés à droite.
  const actif = c.querySelector(".tab.active"), vues = c.querySelector(".vues");
  if (actif && vues) {
    const cache = actif.getBoundingClientRect().right - vues.getBoundingClientRect().left;
    if (cache > 0) c.scrollLeft += cache + 6;
  }
  memoriserOnglets();
}

/** Ferme un onglet (sans confirmation) et libère la session. */
function retirerOnglet(i, message, ok = true) {
  const s = SESSIONS[i];
  if (!s) return;
  s.ferme = true;
  if (s.ws) { try { s.ws.close(); } catch (e) { /* ignoré */ } }
  if (s.term) {
    clearInterval(s.term.minuteur);
    clearTimeout(s.term._debounce);
    s.term.observateur.disconnect();
    if (s.term.selBouge) window.removeEventListener("mousemove", s.term.selBouge);
    if (s.term.selFin) window.removeEventListener("mouseup", s.term.selFin);
  }
  if (s.rdp) {
    clearTimeout(s.rdp._debounce);
    window.removeEventListener("resize", s.rdp.surRedim);
    if (s.rdp.surSouris) {
      window.removeEventListener("mouseup", s.rdp.surSouris);
      window.removeEventListener("mousemove", s.rdp.surSouris);
    }
  }
  if (!MODE_DEMO && s.session_id) {
    apiAppel("DELETE", "/api/sessions/" + encodeURIComponent(s.session_id)).catch(() => {});
  }
  if (s.vue) s.vue.remove();
  SESSIONS.splice(i, 1);
  if (ONGLET_ACTIF >= SESSIONS.length) ONGLET_ACTIF = SESSIONS.length - 1;
  if (ONGLET_ACTIF < 0) ONGLET_ACTIF = -1;
  // En vue partagée, le volet fermé reste vide : le clavier passe à une session
  // déjà affichée plutôt que d'en amener une autre à sa place.
  const affichee = VUES.length > 1 && VUES.find((v) => v && SESSIONS.includes(v));
  if (affichee) ONGLET_ACTIF = SESSIONS.indexOf(affichee);
  activerSession(Math.max(ONGLET_ACTIF, 0));
  if (message) toast(message, ok);
}

/** Fermeture manuelle : dialogue de confirmation, puis DELETE /api/sessions. */
async function demanderFermeture(i) {
  const s = SESSIONS[i];
  if (!s) return;
  if (s.terminee || !reglageActif("ConfirmCloseActiveSession", true)) {
    retirerOnglet(i, "Session fermée");
    return;
  }
  const ok = await confirmer("Fermer la session",
    `La session « ${s.nom} » est active. La fermer maintenant ?`);
  if (!ok) return;
  retirerOnglet(i, "Session fermée");
}

/** Fin de session détectée côté serveur : l'onglet se ferme tout seul. */
function fermerAuto(s, raison, echec) {
  if (s.ferme) return;
  const i = SESSIONS.indexOf(s);
  if (i < 0) return;
  if (!reglageActif("CloseTabOnSessionEnd", true)) {
    s.ferme = true;
    s.terminee = true;
    rendreOnglets();
    toast("Session terminée : " + s.nom + (raison ? " (" + raison + ")" : ""), !echec);
    return;
  }
  retirerOnglet(i, "Session terminée — onglet fermé : " + s.nom + (raison ? " (" + raison + ")" : ""), !echec);
}

/* ============================== terminal VT ============================== */
const PALETTES = {
  "Vert sur noir": { fond: "#080c12", texte: "#a6e3a1", curseur: "#00d9ff" },
  "Gris sur noir": { fond: "#0c0c0c", texte: "#c4c4c4", curseur: "#e0e0e0" },
  "Blanc sur noir": { fond: "#000000", texte: "#ffffff", curseur: "#ffffff" },
  "Solarisé": { fond: "#002b36", texte: "#93a1a1", curseur: "#cb4b16" },
};

/** Police et couleurs d'un terminal, d'après ses réglages. */
function apparenceTerminal(affichage) {
  const a = affichage || {};
  const taille = parseInt(String(a.police || "").match(/(\d+)\s*px/)?.[1], 10) || 13;
  const palette = PALETTES[a.palette] || PALETTES["Vert sur noir"];
  return {
    taille: taille,
    police: `${taille}px "DejaVu Sans Mono","Cascadia Mono",monospace`,
    fond: palette.fond, texte: palette.texte, couleurCurseur: palette.curseur,
  };
}

/* --- sélection de texte dans le terminal (repère cellules) --- */
function celluleDepuisEvent(s, ev) {
  const t = s.term;
  const r = t.canvas.getBoundingClientRect();
  return {
    x: Math.max(0, Math.min(t.colonnes - 1, Math.floor((ev.clientX - r.left) / t.largCar))),
    y: Math.max(0, Math.min(Math.max(0, t.lignes.length - 1), Math.floor((ev.clientY - r.top) / t.hautCar))),
  };
}

/** Sélection normalisée (du coin haut-gauche au coin bas-droite). */
function normaliserSel(sel) {
  let a = { x: sel.x1, y: sel.y1 }, b = { x: sel.x2, y: sel.y2 };
  if (a.y > b.y || (a.y === b.y && a.x > b.x)) { const tmp = a; a = b; b = tmp; }
  return { a, b };
}

/** Texte couvert par la sélection (lignes jointes par \n). */
function texteSelection(s) {
  const sel = s.term && s.term.sel;
  if (!sel) return "";
  const { a, b } = normaliserSel(sel);
  const lignes = s.term.lignes;
  const morceaux = [];
  for (let y = a.y; y <= b.y && y < lignes.length; y++) {
    const texte = lignes[y].texte || [];
    const debut = (y === a.y) ? Math.min(a.x, texte.length) : 0;
    const fin = (y === b.y) ? Math.min(b.x, texte.length) : texte.length;
    morceaux.push(texte.slice(debut, fin).join("").replace(/\s+$/, ""));
  }
  return morceaux.join("\n");
}

function selectionExiste(s) {
  return !!(s && s.term && s.term.sel && texteSelection(s).length > 0);
}

/** Copie la sélection dans le presse-papier (repli execCommand). */
function copierSelection(s) {
  const txt = texteSelection(s);
  if (!txt) return false;
  copierTexte(txt);
  return true;
}

/** Copie un texte : presse-papier natif (fenêtre native) → API navigateur →
    repli execCommand. Un seul chemin doit réussir. */
function copierTexte(txt) {
  const lignes = txt.split("\n").length;
  // 1. Fenêtre native : le presse-papier est géré par l'application.
  if (window.ipc && window.ipc.postMessage) {
    window.ipc.postMessage("copier:" + txt);
    toast("Copié : " + lignes + " ligne(s)");
    return true;
  }
  const repli = () => {
    const zone = document.createElement("textarea");
    zone.value = txt;
    zone.style.cssText = "position:fixed;opacity:0;left:0;top:0;";
    document.body.appendChild(zone);
    zone.select();
    let ok = false;
    try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
    zone.remove();
    toast(ok ? "Copié : " + lignes + " ligne(s)" : "Copie impossible dans ce contexte", ok);
  };
  // 2. API presse-papier (contexte sécurisé)…
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard.writeText(txt)
      .then(() => toast("Copié : " + lignes + " ligne(s)"))
      .catch(repli);
    return true;
  }
  // 3. …sinon repli historique.
  repli();
  return true;
}

/** Un collage ne part vers la session que s'il la vise : jamais celui d'un
    champ (mot de passe compris), d'une fenêtre ouverte ou de l'écran du coffre. */
function collageVersSession(cible) {
  if (cible && cible.closest && cible.closest("input, textarea, select, [contenteditable]")) return false;
  return !coffreVerrouille() && !$(".modal.open, .settings.open, .adv.open, .fichiers.open");
}

/** Un clic dans une session lui rend le clavier : le dessin empêche le geste
    habituel du navigateur, et le champ de recherche le gardait. */
function quitterLeChamp() {
  const a = document.activeElement;
  if (a && a.closest("input, textarea, select")) a.blur();
}

/** Colle le presse-papier dans la session terminal. */
/** Collage depuis le presse-papier système (appelé par la fenêtre native). */
function collerNatif(txt) {
  if (!txt) return;
  if (!collageVersSession(document.activeElement)) return;
  const s = sessionCourante();
  if (s && s.type === "term") {
    envoyerJSON(s, { t: "saisie", data: txt });
    return;
  }
  if (s && s.type === "rdp") {
    // En RDP, le collage transmet les caractères un par un (unicode).
    for (const ch of txt) {
      envoyerJSON(s, { t: "unicode", code: ch.codePointAt(0) });
    }
    return;
  }
  toast("Aucune session pour coller", false);
}

function collerTerminal(s) {
  if (!s || s.type !== "term") return;
  // Fenêtre native : le presse-papier est demandé à l'application.
  if (window.ipc && window.ipc.postMessage) {
    window.ipc.postMessage("coller");
    return;
  }
  if (navigator.clipboard && navigator.clipboard.readText) {
    navigator.clipboard.readText()
      .then((txt) => {
        if (txt) envoyerJSON(s, { t: "saisie", data: txt });
        else toast("Presse-papier vide", false);
      })
      .catch(() => toast("Collage refusé par le navigateur — essayez Ctrl+Maj+V", false));
  } else {
    toast("Collage : utilisez Ctrl+Maj+V ou le menu du navigateur", false);
  }
}

function initialiserTerminal(s, canvas) {
  s.term = {
    canvas: canvas,
    ctx: canvas.getContext("2d"),
    lignes: [],                 // [{texte, styles:[[debut,fin,fg,bg,at],…]}]
    curseur: { x: 0, y: 0, visible: true },
    colonnes: 80, lignesN: 24,
    largCar: 8, hautCar: 22,
    clignot: true,
    ...apparenceTerminal(s.affichage),
    sel: null, selDrag: false,  // sélection de texte (repère cellules)
  };
  mesurerTerminal(s);
  dessinerTerminal(s);
  s.term.minuteur = setInterval(() => {
    s.term.clignot = (s.affichage && s.affichage.curseur === false) || !s.term.clignot;
    // Un onglet caché n'est pas redessiné : il l'est quand on y revient.
    if (sessionCourante() === s && !document.hidden) dessinerTerminal(s);
  }, 530);

  // --- historique : molette (3 lignes par cran) ---
  canvas.addEventListener("wheel", (ev) => {
    ev.preventDefault();
    envoyerJSON(s, { t: "defiler", lignes: ev.deltaY < 0 ? 3 : -3 });
  }, { passive: false });

  // --- sélection de texte à la souris ---
  canvas.addEventListener("mousedown", (ev) => {
    quitterLeChamp();
    if (ev.button !== 0) return;
    ev.preventDefault();
    const c = celluleDepuisEvent(s, ev);
    s.term.sel = { x1: c.x, y1: c.y, x2: c.x, y2: c.y };
    s.term.selDrag = true;
    dessinerTerminal(s);
  });
  s.term.selBouge = (ev) => {
    if (!s.term.selDrag || !s.term.sel) return;
    const c = celluleDepuisEvent(s, ev);
    s.term.sel.x2 = c.x;
    s.term.sel.y2 = c.y;
    dessinerTerminal(s);
  };
  s.term.selFin = () => { s.term.selDrag = false; };
  window.addEventListener("mousemove", s.term.selBouge);
  window.addEventListener("mouseup", s.term.selFin);
  // double-clic : sélection du mot sous le curseur
  canvas.addEventListener("dblclick", (ev) => {
    const c = celluleDepuisEvent(s, ev);
    const ligne = s.term.lignes[c.y];
    if (!ligne) return;
    const texte = ligne.texte || [];
    const sep = (ch) => !ch || /\s/.test(ch);
    let d = c.x, f = c.x;
    while (d > 0 && !sep(texte[d - 1])) d--;
    while (f < texte.length && !sep(texte[f])) f++;
    s.term.sel = { x1: d, y1: c.y, x2: f, y2: c.y };
    dessinerTerminal(s);
  });

  // « Copier-coller automatique » : la sélection est copiée, le clic du
  // milieu colle.
  if (!s.affichage || s.affichage.copier_coller !== false) {
    canvas.addEventListener("mouseup", (ev) => {
      if (ev.button === 0 && selectionExiste(s)) copierSelection(s);
    });
    canvas.addEventListener("mousedown", (ev) => {
      if (ev.button === 1) { ev.preventDefault(); collerTerminal(s); }
    });
  }

  // le redimensionnement est mesuré puis annoncé au serveur
  s.term.surRedim = () => {
    // Onglet masqué : rien à mesurer, il le sera en redevenant visible.
    if (!canvas.clientWidth) return;
    clearTimeout(s.term._debounce);
    s.term._debounce = setTimeout(() => {
      mesurerTerminal(s);
      dessinerTerminal(s);
      envoyerTailleTerm(s);
    }, 250);
  };
  s.term.observateur = new ResizeObserver(s.term.surRedim);
  s.term.observateur.observe(canvas);

  connecterTerminal(s);
}

/** Cellule en pixels physiques entiers, deux fois plus haute que large : les
    demi-blocs d'un QR code sont alors des carrés jointifs. */
function geometrieCellule(avance, dpr) {
  const px = Math.max(Math.ceil(4 * dpr), Math.round(avance * dpr));
  return { largCar: px / dpr, hautCar: 2 * px / dpr };
}

/** Mesure un caractère monospace et déduit la grille (colonnes × lignes). */
function mesurerTerminal(s) {
  const t = s.term;
  const larg = t.canvas.clientWidth || 640;
  const haut = t.canvas.clientHeight || 400;
  const dpr = window.devicePixelRatio || 1;
  t.canvas.width = Math.max(1, Math.floor(larg * dpr));
  t.canvas.height = Math.max(1, Math.floor(haut * dpr));
  t.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  t.ctx.font = t.police;
  t.canvas.parentElement.style.background = t.fond;
  const m = t.ctx.measureText("MMMMMMMMMM");
  Object.assign(t, geometrieCellule(m.width / 10, dpr));
  t.colonnes = Math.max(20, Math.floor(larg / t.largCar));
  t.lignesN = Math.max(5, Math.floor(haut / t.hautCar));
}

function envoyerTailleTerm(s) {
  envoyerJSON(s, { t: "taille", colonnes: s.term.colonnes, lignes: s.term.lignesN });
}

/** Redessine la grille complète (redessin demandé par le serveur). */
function dessinerTerminal(s) {
  const t = s.term;
  const ctx = t.ctx;
  const larg = t.canvas.clientWidth || 640;
  const haut = t.canvas.clientHeight || 400;
  ctx.fillStyle = t.fond;
  ctx.fillRect(0, 0, larg, haut);
  ctx.textBaseline = "top";
  const selN = t.sel ? normaliserSel(t.sel) : null;

  t.lignes.forEach((ligne, y) => {
    const texte = ligne.texte || [];
    const styles = ligne.styles || [];
    if (selN && y >= selN.a.y && y <= selN.b.y) {
      const debut = Math.max(0, Math.min(texte.length, (y === selN.a.y) ? selN.a.x : 0));
      const fin = Math.max(debut, Math.min(texte.length, (y === selN.b.y) ? selN.b.x : texte.length));
      if (fin > debut) {
        ctx.fillStyle = "rgba(56,189,248,0.30)";
        ctx.fillRect(debut * t.largCar, y * t.hautCar, (fin - debut) * t.largCar, t.hautCar);
      }
    }
    let pos = 0;
    const segments = styles.slice().sort((a, b) => a[0] - b[0]);
    segments.forEach((sp) => {
      const debut = Math.max(0, Math.min(texte.length, sp[0]));
      const fin = Math.max(debut, Math.min(texte.length, sp[1]));
      if (debut > pos) dessinerFragment(ctx, texte.slice(pos, debut), pos, y, t, null, null, 0);
      dessinerFragment(ctx, texte.slice(debut, fin), debut, y, t, sp[2], sp[3], sp[4] || 0);
      pos = fin;
    });
    if (pos < texte.length) dessinerFragment(ctx, texte.slice(pos), pos, y, t, null, null, 0);
  });

  // curseur clignotant
  const c = t.curseur;
  if (c.visible && t.clignot) {
    ctx.fillStyle = t.couleurCurseur;
    ctx.globalAlpha = 0.85;
    ctx.fillRect(c.x * t.largCar, c.y * t.hautCar, t.largCar, t.hautCar);
    ctx.globalAlpha = 1;
  }
}

/* Attributs de style (entier « bit à bit ») : bit 1 = gras, bit 2 = atténué,
   bit 3 = italique, bit 4 = souligné, bit 5 = inversé. */
const AT_GRAS = 1, AT_ATTENUE = 2, AT_ITALIQUE = 4, AT_SOULIGNE = 8, AT_INVERSE = 16;

/* Caractères de bloc → quarts de cellule peints : 1 haut gauche, 2 haut droit,
   4 bas gauche, 8 bas droit. */
const QUARTS = {
  "\u2580": 3, "\u2584": 12, "\u2588": 15, "\u258c": 5, "\u2590": 10,
  "\u2596": 4, "\u2597": 8, "\u2598": 1, "\u2599": 13, "\u259a": 9,
  "\u259b": 7, "\u259c": 11, "\u259d": 2, "\u259e": 6, "\u259f": 14,
};
const TRAMES = { "\u2591": 0.25, "\u2592": 0.5, "\u2593": 0.75 };

function dessinerFragment(ctx, texte, col, ligne, t, fg, bg, at) {
  if (!texte.length) return;
  at = at || 0;
  const x = col * t.largCar;
  const y = ligne * t.hautCar;
  const largeur = texte.length * t.largCar;
  const inverser = !!(at & AT_INVERSE);
  const fond = inverser ? (fg || t.texte) : (bg || t.fond);
  const encre = inverser ? (bg || t.fond) : (fg || t.texte);
  if (fond !== t.fond || inverser) {
    ctx.fillStyle = fond;
    ctx.fillRect(x, y, largeur, t.hautCar);
  }
  const gras = !!(at & AT_GRAS);
  const italique = !!(at & AT_ITALIQUE);
  const opacite = (at & AT_ATTENUE) ? 0.55 : 1;
  const pos = (t.hautCar - t.taille) / 2 - 1;
  const demiL = t.largCar / 2, demiH = t.hautCar / 2;

  ctx.font = (italique ? "italic " : "") + (gras ? "bold " : "") + t.police;
  ctx.fillStyle = encre;
  texte.forEach((ch, i) => {
    if (ch === " ") return;
    const cx = x + i * t.largCar;
    ctx.globalAlpha = opacite * (TRAMES[ch] || 1);
    // Les blocs sont peints : un glyphe ne remplit pas exactement la cellule.
    const quarts = TRAMES[ch] ? 15 : QUARTS[ch];
    if (!quarts) {
      ctx.fillText(ch, cx, y + pos);
    } else if (quarts === 15) {
      ctx.fillRect(cx, y, t.largCar, t.hautCar);
    } else {
      for (let q = 0; q < 4; q++) {
        if (quarts & (1 << q)) ctx.fillRect(cx + (q % 2) * demiL, y + (q >> 1) * demiH, demiL, demiH);
      }
    }
  });
  ctx.globalAlpha = 1;
  if (at & AT_SOULIGNE) ctx.fillRect(x, y + t.hautCar - 2, largeur, 1);
}

/* ---------------- encodage clavier (client → serveur VT) ---------------- */
/** Séquence VT à envoyer pour un événement clavier (null = non géré). */
function encoderClavier(e) {
  const k = e.key;
  if (e.metaKey) return null;
  if (e.ctrlKey && !e.altKey) {
    if (k === " " || k === "Spacebar") return "\x00";           // Ctrl+Espace
    if (k.length === 1) {
      const c = k.toLowerCase().charCodeAt(0);
      if (c >= 97 && c <= 122) return String.fromCharCode(c - 96);  // Ctrl+A..Z
    }
  }
  switch (k) {
    case "Enter": return "\r";
    case "Backspace": return "\x7f";
    case "Tab": return "\t";
    case "Escape": return "\x1b";
    case "Delete": return "\x1b[3~";
    case "ArrowUp": return sequenceFleche("A", e);
    case "ArrowDown": return sequenceFleche("B", e);
    case "ArrowRight": return sequenceFleche("C", e);
    case "ArrowLeft": return sequenceFleche("D", e);
    case "Home": return "\x1b[H";
    case "End": return "\x1b[F";
    case "PageUp": return "\x1b[5~";
    case "PageDown": return "\x1b[6~";
    default: break;
  }
  if (k.length === 1) return k;      // caractère simple (UTF-8)
  return null;
}

function sequenceFleche(sens, e) {
  const mod = 1 + (e.shiftKey ? 1 : 0) + (e.altKey ? 2 : 0) + (e.ctrlKey ? 4 : 0);
  return mod > 1 ? `\x1b[1;${mod}${sens}` : `\x1b[${sens}`;
}

function connecterTerminal(s) {
  const ws = new WebSocket(wsUrl("/ws/session/" + encodeURIComponent(s.session_id)));
  s.ws = ws;
  ws.onopen = () => envoyerTailleTerm(s);
  ws.onmessage = (ev) => {
    s.octets += typeof ev.data === "string" ? ev.data.length : (ev.data.size || 0);
    let m;
    try { m = JSON.parse(ev.data); } catch (e) { return; }
    if (m.t === "ecran") {
      s.term.lignes = (m.lignes || []).map((l) => ({ ...l, texte: Array.from(l.texte || "") }));
      if (m.curseur) s.term.curseur = m.curseur;
      if (sessionCourante() === s) dessinerTerminal(s);
    } else if (m.t === "fin") {
      fermerAuto(s, m.raison || "", m.echec);
    } else if (m.t === "cle_ssh") {
      demanderCleSsh(s.idNoeud, m);
    } else if (m.t === "erreur") {
      toast(m.message || "Erreur du terminal", false);
    }
  };
  ws.onclose = () => {
    if (!s.ferme) fermerAuto(s, "connexion interrompue", true);
  };
}

/* ================================ bureau RDP ============================= */
/* Scancodes PS/2 étendus, depuis event.code. */
const SCAN_LETTRES = [0x1e, 0x30, 0x2e, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24,
  0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1f, 0x14, 0x16, 0x2f, 0x11, 0x2d, 0x15, 0x2c];
const SCAN_F = [0x3b, 0x3c, 0x3d, 0x3e, 0x3f, 0x40, 0x41, 0x42, 0x43, 0x44, 0x57, 0x58];
const SCAN = {};
"ABCDEFGHIJKLMNOPQRSTUVWXYZ".split("").forEach((L, i) => { SCAN["Key" + L] = SCAN_LETTRES[i]; });
"0123456789".split("").forEach((D, i) => { SCAN["Digit" + D] = [0x0b, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a][i]; });
SCAN_F.forEach((code, i) => { SCAN["F" + (i + 1)] = code; });
Object.assign(SCAN, {
  Enter: 0x1c, Escape: 0x01, Backspace: 0x0e, Tab: 0x0f, Space: 0x39,
  Minus: 0x0c, Equal: 0x0d, BracketLeft: 0x1a, BracketRight: 0x1b, Backslash: 0x2b,
  Semicolon: 0x27, Quote: 0x28, Backquote: 0x29, Comma: 0x33, Period: 0x34, Slash: 0x35,
  CapsLock: 0x3a, ShiftLeft: 0x2a, ShiftRight: 0x36, ControlLeft: 0x1d, ControlRight: 0x1d,
  AltLeft: 0x38, AltRight: 0x38, ArrowUp: 0x48, ArrowDown: 0x50, ArrowLeft: 0x4b, ArrowRight: 0x4d,
  Home: 0x47, End: 0x4f, PageUp: 0x49, PageDown: 0x51, Insert: 0x52, Delete: 0x53,
});
/* Touches envoyées avec le drapeau « étendu ». */
const SCAN_ETENDUS = new Set(["ControlRight", "AltRight", "ArrowUp", "ArrowDown",
  "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown", "Insert", "Delete"]);

/** Mode « Plein écran » : colonne masquée et fenêtre agrandie. */
function occuperTout() {
  if (!document.body.classList.contains("sans-colonne")) basculerColonne();
  // la fenêtre native ne sait que basculer : n'agrandir que si elle ne l'est pas
  if (window.innerWidth < screen.availWidth - 8) basculerPleinEcran();
}

function initialiserRdp(s, canvas) {
  s.rdp = {
    canvas: canvas,
    ctx: canvas.getContext("2d"),
    // Espace du bureau DISTANT : les trames arrivent dans ces coordonnées et
    // le canvas les reçoit telles quelles ; l'affichage est mis à l'échelle
    // par CSS (souris et image partagent donc le même repère).
    largeur: (s.affichage && s.affichage.largeur) || 1280,
    hauteur: (s.affichage && s.affichage.hauteur) || 720,
    drag: false,
    dernierDeplace: 0,
    visible: true,   // le serveur local le suppose à l'ouverture
  };
  canvas.width = s.rdp.largeur;
  canvas.height = s.rdp.hauteur;

  if (s.affichage && s.affichage.plein_ecran) occuperTout();
  s.rdp.surRedim = () => {
    // Résolution fixe, ou redimensionnement dynamique coupé : la taille
    // n'est demandée qu'une fois, à l'ouverture.
    const fixe = s.affichage && s.affichage.dynamique === false;
    if (fixe && (s.affichage.largeur || s.rdp.dimensionnee)) return;
    clearTimeout(s.rdp._debounce);
    s.rdp._debounce = setTimeout(() => demanderTailleRdp(s), 300);
  };
  window.addEventListener("resize", s.rdp.surRedim);

  // --- souris (repère du bureau distant, échelle CSS → pixels distants) ---
  const pos = (ev) => {
    const r = canvas.getBoundingClientRect();
    return {
      x: Math.max(0, Math.min(canvas.width - 1,
        Math.round((ev.clientX - r.left) * (canvas.width / r.width)))),
      y: Math.max(0, Math.min(canvas.height - 1,
        Math.round((ev.clientY - r.top) * (canvas.height / r.height)))),
    };
  };
  const boutons = ["gauche", "milieu", "droite", "x1", "x2"];
  canvas.addEventListener("mousedown", (ev) => {
    ev.preventDefault();
    quitterLeChamp();
    const p = pos(ev);
    s.rdp.drag = true;
    envoyerJSON(s, { t: "souris", x: p.x, y: p.y, bouton: boutons[ev.button] || "gauche", presse: true });
  });
  // Le relâchement est TOUJOURS transmis, même après un glissement hors du
  // canvas — sinon le bouton distant reste enfoncé pour toujours (règle
  // héritée de moskito-ui). Le déplacement enfoncé suit la souris partout.
  s.rdp.surSouris = (ev) => {
    if (ev.type === "mouseup") {
      if (!s.rdp.drag) return;
      s.rdp.drag = false;
      const p = pos(ev);
      envoyerJSON(s, { t: "souris", x: p.x, y: p.y, bouton: boutons[ev.button] || "gauche", presse: false });
    } else if (s.rdp.drag) {
      const maintenant = Date.now();
      if (maintenant - s.rdp.dernierDeplace < 33) return;
      s.rdp.dernierDeplace = maintenant;
      const p = pos(ev);
      envoyerJSON(s, { t: "deplace", x: p.x, y: p.y });
    }
  };
  window.addEventListener("mouseup", s.rdp.surSouris);
  window.addEventListener("mousemove", s.rdp.surSouris);
  canvas.addEventListener("contextmenu", (ev) => ev.preventDefault());
  canvas.addEventListener("mousemove", (ev) => {
    if (s.rdp.drag) return;   // géré par le suivi global ci-dessus
    const maintenant = Date.now();
    if (maintenant - s.rdp.dernierDeplace < 33) return;
    s.rdp.dernierDeplace = maintenant;
    const p = pos(ev);
    envoyerJSON(s, { t: "deplace", x: p.x, y: p.y });
  });
  canvas.addEventListener("wheel", (ev) => {
    ev.preventDefault();
    const p = pos(ev);
    envoyerJSON(s, { t: "molette", x: p.x, y: p.y, delta: ev.deltaY > 0 ? -1 : 1 });
  }, { passive: false });

  connecterRdp(s);
}

/** Demande au serveur la taille visible du bureau ; le canvas ne change pas de
    repère tant que le bureau distant n'a pas appliqué la résolution. */
function demanderTailleRdp(s) {
  const r = s.rdp.canvas.getBoundingClientRect();
  // Onglet masqué : rien à mesurer, il le sera en redevenant visible.
  if (!r.width || !r.height) return;
  if (!s.ws || s.ws.readyState !== 1) return;
  const voulue = Math.round(r.width) + "x" + Math.round(r.height);
  if (voulue === s.rdp.demandee) return;
  s.rdp.demandee = voulue;
  s.rdp.dimensionnee = true;
  envoyerJSON(s, { t: "taille", largeur: Math.round(r.width), hauteur: Math.round(r.height) });
}

/** Dit au serveur local si ce bureau distant est à l'écran. */
function annoncerVisibilite(s) {
  if (!s.rdp || !s.ws || s.ws.readyState !== 1) return;
  const visible = VUES.includes(s);
  if (visible === s.rdp.visible) return;
  s.rdp.visible = visible;
  envoyerJSON(s, { t: "visible", visible });
}

function connecterRdp(s) {
  const ws = new WebSocket(wsUrl("/ws/session/" + encodeURIComponent(s.session_id)));
  ws.binaryType = "arraybuffer";
  s.ws = ws;
  // La connexion RDP part avec la bonne taille : seuls restent à dire ce qui
  // est affiché, puis la place réellement disponible.
  ws.onopen = () => {
    annoncerVisibilite(s);
    s.rdp.surRedim();
  };
  ws.onmessage = (ev) => {
    if (typeof ev.data === "string") {
      s.octets += ev.data.length;
      let m;
      try { m = JSON.parse(ev.data); } catch (e) { return; }
      if (m.t === "taille") {
        // Le canvas garde le repère du bureau distant ; un redimensionnement
        // effaçant l'image, on ne l'effectue qu'en cas de vrai changement.
        if (s.rdp.canvas.width !== m.largeur || s.rdp.canvas.height !== m.hauteur) {
          s.rdp.canvas.width = m.largeur;
          s.rdp.canvas.height = m.hauteur;
        }
        s.rdp.largeur = m.largeur;
        s.rdp.hauteur = m.hauteur;
      } else if (m.t === "fin") {
        fermerAuto(s, m.raison || "", m.echec);
      } else if (m.t === "avertissement") {
        toast(m.message, false);
      } else if (m.t === "certificat") {
        demanderCertificat(s, m.empreinte);
      } else if (m.t === "cle_ssh") {
        demanderCleSsh(s.idNoeud, m);
      } else if (m.t === "erreur") {
        toast(m.message || "Erreur RDP", false);
      }
      return;
    }
    s.octets += ev.data.byteLength || 0;
    dessinerBinaireRdp(s, ev.data);
  };
  ws.onclose = () => {
    if (!s.ferme) fermerAuto(s, "connexion interrompue", true);
  };
}

/** Certificat inconnu : l'accepter l'enregistre avec la connexion. */
async function demanderCertificat(s, empreinte) {
  const n = trouverNoeud(s.idNoeud);
  if (!n) return;
  const ok = valParam(n, "Rdp.Secu.Empreinte", "")
    ? await confirmer("Le certificat du serveur a changé",
      `Attention : « ${s.nom} » ne présente plus le certificat enregistré. Le serveur a pu le ` +
      `renouveler, ou quelqu'un s'interpose sur le réseau. Nouvelle empreinte SHA-256 : ` +
      `${empreinte}. N'acceptez que si ce changement est attendu.`)
    : await confirmer("Certificat inconnu",
      `L'identité du serveur « ${s.nom} » ne peut pas être vérifiée. ` +
      `Empreinte SHA-256 : ${empreinte}. Faire confiance à ce certificat et se connecter ?`);
  if (!ok) return;
  n.params = n.params || {};
  n.params["Rdp.Secu.Empreinte"] = empreinte;
  try { await apiAppel("PUT", "/api/noeud", corpsNoeud(n)); }
  catch (err) { toast("Échec : " + err.message, false); return; }
  ouvrirSession(n, false, false);
}

/** Accepter la clé d'un serveur SSH : elle est enregistrée avec la connexion
    qui désigne ce serveur (la connexion elle-même, ou son tunnel). */
async function accepterCleSsh(q) {
  const n = trouverNoeud(q.noeud);
  if (!n) return false;
  const ok = q.changee
    ? await confirmer("La clé du serveur a changé",
        `Attention : ${q.serveur} ne présente plus la clé enregistrée. Le serveur a pu être ` +
        `réinstallé, ou quelqu'un s'interpose sur le réseau. Nouvelle clé : ${q.cle}. ` +
        `N'acceptez que si ce changement est attendu.`)
    : await confirmer("Nouveau serveur SSH",
        `Première connexion à ${q.serveur} depuis cette connexion. Empreinte de sa clé : ` +
        `${q.cle}. Faire confiance à ce serveur et continuer ?`);
  if (!ok) return false;
  n.params = n.params || {};
  n.params[q.reglage] = q.valeur;
  try { await apiAppel("PUT", "/api/noeud", corpsNoeud(n)); }
  catch (err) { toast("Échec : " + err.message, false); return false; }
  return true;
}

/** Clé à vérifier à l'ouverture d'une session : acceptée, la session repart. */
async function demanderCleSsh(idSession, q) {
  if (!(await accepterCleSsh(q))) return;
  const n = trouverNoeud(idSession);
  if (n) ouvrirSession(n, false, false);
}

/** Flux binaire : en-tête 16 octets (x, y, largeur, hauteur en u32 LE) + RGBA. */
function dessinerBinaireRdp(s, buf) {
  if (buf.byteLength < 16) return;
  const v = new DataView(buf);
  const x = v.getUint32(0, true);
  const y = v.getUint32(4, true);
  const w = v.getUint32(8, true);
  const h = v.getUint32(12, true);
  if (x === 0xFFFFFFFF) { jouerSon(s, buf, y, w, h); return; }
  if (w === 0 || h === 0) return;
  if (buf.byteLength < 16 + w * h * 4) return;
  const pixels = new Uint8ClampedArray(buf, 16, w * h * 4);
  if (pixels.length < w * h * 4) return;
  try {
    s.rdp.ctx.putImageData(new ImageData(pixels, w, h), x, y);
  } catch (e) { /* image incohérente : ignorée */ }
}

let AUDIO = null;

/** Son RDP : PCM 16 bits entrelacé, mis bout à bout. Au-delà d'une
    demi-seconde de retard, on recale sur le présent. */
function jouerSon(s, buf, frequence, canaux, taille) {
  if (!canaux || buf.byteLength < 16 + taille) return;
  AUDIO = AUDIO || new (window.AudioContext || window.webkitAudioContext)();
  if (AUDIO.state === "suspended") AUDIO.resume();
  const echantillons = new Int16Array(buf, 16, Math.floor(taille / 2));
  const n = Math.floor(echantillons.length / canaux);
  if (!n) return;
  const bloc = AUDIO.createBuffer(canaux, n, frequence);
  for (let c = 0; c < canaux; c++) {
    const voie = bloc.getChannelData(c);
    for (let i = 0; i < n; i++) voie[i] = echantillons[i * canaux + c] / 32768;
  }
  const source = AUDIO.createBufferSource();
  source.buffer = bloc;
  source.connect(AUDIO.destination);
  const maintenant = AUDIO.currentTime;
  if (!s.son || s.son < maintenant || s.son > maintenant + 0.5) s.son = maintenant + 0.05;
  source.start(s.son);
  s.son += bloc.duration;
}

/** Clavier RDP : caractères imprimables en unicode (indépendants de la
    disposition du poste distant), touches spéciales en scancodes PS/2. */
function toucheRdp(s, e, presse) {
  const altgr = typeof e.getModifierState === "function" && e.getModifierState("AltGraph");
  const imprimable = e.key && e.key.length === 1 && !e.metaKey && ((!e.ctrlKey && !e.altKey) || altgr);
  if (imprimable) {
    if (presse && !e.repeat) envoyerJSON(s, { t: "unicode", code: e.key.codePointAt(0) });
    return;
  }
  const code = SCAN[e.code];
  if (code === undefined) return;
  if (presse && e.repeat) return;
  envoyerJSON(s, {
    t: "touche", scancode: code, presse: presse,
    etendue: SCAN_ETENDUS.has(e.code),
  });
}

/** Ctrl+Alt+Suppr envoyé au poste distant. */
function envoyerCtrlAltSuppr(s) {
  if (!s || s.type !== "rdp") return;
  const seq = [
    { t: "touche", scancode: 0x1d, presse: true, etendue: false },
    { t: "touche", scancode: 0x38, presse: true, etendue: false },
    { t: "touche", scancode: 0x53, presse: true, etendue: true },
    { t: "touche", scancode: 0x53, presse: false, etendue: true },
    { t: "touche", scancode: 0x38, presse: false, etendue: false },
    { t: "touche", scancode: 0x1d, presse: false, etendue: false },
  ];
  seq.forEach((m) => envoyerJSON(s, m));
}

/* ------------------- envoi vers le serveur de session -------------------- */
function envoyerJSON(s, objet) {
  if (!s.ws || s.ws.readyState !== 1) return;
  const texte = JSON.stringify(objet);
  s.ws.send(texte);
  s.octets += texte.length;
}

/* ================================ métriques ============================== */
function majMetriques() {
  remplirMetriques();
  $$(".metrics .chip:not(.live)").forEach((c) => {
    c.hidden = c.querySelector("b").textContent === "—";
  });
}

function remplirMetriques() {
  const s = sessionCourante();
  const st = $("#m-state");
  if (!s) {
    if (st) st.textContent = "Aucune session";
    const n = SELECTION;
    $("#m-host").textContent = n && !n.dossier ? (n.hote || "—") : "—";
    $("#m-port").textContent = n && !n.dossier ? (n.port || "—") : "—";
    $("#m-user").textContent = n && n.utilisateur ? n.utilisateur : "—";
    $("#m-res").textContent = "—";
    $("#m-debit").textContent = "—";
    $("#m-dur").textContent = "—";
    $("#m-chiff").textContent = "—";
    return;
  }
  if (st) st.textContent = "Session ouverte";
  $("#m-host").textContent = s.hote || "—";
  $("#m-port").textContent = s.port || "—";
  $("#m-user").textContent = s.utilisateur || "—";

  if (MODE_DEMO) {
    // valeurs de démonstration identiques à la maquette
    $("#m-res").textContent = "1280 × 800";
    $("#m-debit").textContent = "0 o/s";
    $("#m-dur").textContent = "12 min";
    $("#m-chiff").textContent = "TLS";
    return;
  }
  if (s.type === "term" && s.term) {
    $("#m-res").textContent = s.term.colonnes + " × " + s.term.lignesN;
  } else if (s.type === "rdp" && s.rdp) {
    $("#m-res").textContent = s.rdp.largeur + " × " + s.rdp.hauteur;
  } else {
    $("#m-res").textContent = "—";
  }
  $("#m-debit").textContent = debitLisible(Math.round((s.octets - s.dernierDebit) / 5));
  $("#m-dur").textContent = dureeLisible(Date.now() - s.ouverte);
  $("#m-chiff").textContent = chiffrementSession(s);
}

/** Chiffrement entre ce poste et le serveur, selon le protocole. */
function chiffrementSession(s) {
  if (s.type === "rdp") return "TLS";
  const n = trouverNoeud(s.idNoeud);
  const protocole = ((n && n.protocole) || "").toUpperCase();
  if (protocole.startsWith("SSH")) return "SSH-2";
  return protocole === "TELNET" ? "Aucun" : "—";
}

/* =============================== synchronisation ========================= */
let REVISION_COFFRE = null;

async function chargerSync() {
  if (MODE_DEMO) return;
  let e;
  try { e = await apiAppel("GET", "/api/sync/etat"); }
  catch (err) { return; }   // on garde le contenu de démonstration
  const actif = e.actif !== false;
  const etatTxt = e.message || (actif ? "Synchronisé" : "Synchronisation");
  $("#sync-etat").textContent = etatTxt;
  $("#sync-titre").textContent = e.message || (actif ? "Synchronisation à jour" : "Synchronisation inactive");
  $("#sync-dernier").textContent = e.dernier_passage
    ? "dernier passage : " + heureCourte(e.dernier_passage) : "aucun passage";
  $("#sync-age").textContent = e.dernier_passage
    ? "il y a " + dureeLisible(Date.now() - new Date(e.dernier_passage).getTime()) : "—";

  $("#sync-imposer").style.display = e.recul ? "" : "none";

  // Coffre relu (reçu du serveur ou du dossier) : l'arbre affiché est périmé.
  const relu = REVISION_COFFRE !== null && e.revision !== REVISION_COFFRE;
  REVISION_COFFRE = e.revision;
  if (relu) await chargerEtat().catch(() => {});

  const panneau = $("#sync-panel");
  $$(".sp-item", panneau).forEach((x) => x.remove());
  (e.changements || []).forEach((c) => {
    const el = document.createElement("div");
    el.className = "sp-item";
    const poussé = c.sens === "pousse";
    el.innerHTML = `<div class="ic2 ${poussé ? "up" : "down"}">${poussé ? "↑" : "↓"}</div>` +
      `<div class="txt"><b>${echapper(c.fichier)}</b> ${echapper(c.resume || "")}` +
      `<br><span style="color:var(--text-3)">${poussé ? "envoyé" : "reçu"}</span></div>` +
      `<div class="when">${c.date ? dateCourte(c.date) : ""}</div>`;
    panneau.appendChild(el);
  });
}

async function syncAction(chemin, libelle) {
  if (MODE_DEMO) { toast(libelle + " (démo)"); return; }
  try {
    const rep = await apiAppel("POST", chemin);
    toast(rep.message || (libelle + " effectuée"));
    chargerSync();
  } catch (err) {
    toast(libelle + " impossible : " + err.message, false);
  }
}

const ICONE_DOSSIER = '<svg class="ic-dossier" width="16" height="16" viewBox="0 0 16 16" fill="none" ' +
  'stroke="currentColor" stroke-width="1.4"><path d="M1.7 4.2a1 1 0 0 1 1-1h3.2l1.6 1.7h5.8a1 1 0 0 1 1 1v6a1 1 0 0 1-1 1H2.7a1 1 0 0 1-1-1z"/></svg>';

/** Applique un thème (clair par défaut — plat, sans reflets). */
const THEMES = ["clair", "sobre", "neutre", "gaming", "terminal"];
/* L'option enregistre le libellé de la carte (ou un ancien libellé). */
const THEMES_LIBELLES = {
  "marine": "clair", "nuit": "sobre", "nuit sobre": "sobre", "sombre": "sobre", "gaming néon": "gaming",
};
function idTheme(nom) {
  const cle = String(nom || "").toLowerCase();
  const id = THEMES_LIBELLES[cle] || cle;
  return THEMES.includes(id) ? id : "clair";
}
function appliquerTheme(nom) {
  const id = idTheme(nom);
  document.body.classList.remove(...THEMES.map((x) => "theme-" + x));
  document.body.classList.add("theme-" + id);
  // « Neutre » reprend la base claire et n'en change que les couleurs.
  if (id === "neutre") document.body.classList.add("theme-clair");
  document.querySelectorAll(".theme").forEach((el) => {
    el.classList.toggle("on", el.dataset.theme === id);
  });
  return id;
}

/* ========================= réglages appliqués =========================== */
/** Vrai si le réglage est actif (`defaut` tant qu'il n'est pas connu). */
function reglageActif(cle, defaut) {
  const v = OPTIONS[cle];
  return v === undefined ? defaut : String(v) === "true";
}

function appliquerApparence() {
  appliquerLangue(OPTIONS.Language);
  const b = document.body.classList;
  b.toggle("densite-compacte", OPTIONS.UiDensity === "Compacte");
  b.toggle("densite-aeree", OPTIONS.UiDensity === "Aérée");
  b.toggle("sans-lueur", !reglageActif("NeonGlow", true));
  b.toggle("sans-animations", !reglageActif("Animations", true));
  b.toggle("sans-metriques", !reglageActif("ShowMetricsBar", true));
  const menuMetriques = document.querySelector('[data-act="Barre de métriques"] span');
  if (menuMetriques) {
    menuMetriques.textContent = (reglageActif("ShowMetricsBar", true) ? "☑" : "☐") + " Barre de métriques";
  }
  b.toggle("sans-hotes", !reglageActif("ShowTreeHosts", true));
  b.toggle("sans-badges", !reglageActif("ShowTreeBadges", true));
  const px = Number(OPTIONS.UiFontSize) || 13;
  document.documentElement.style.setProperty("--ech", String(px / 13));
}

function enregistrerOptions() {
  if (!MODE_DEMO) apiAppel("PUT", "/api/options", OPTIONS).catch(() => {});
}

/* --- onglets à rouvrir au prochain lancement --- */
let ONGLETS_RESTAURES = false;
function memoriserOnglets() {
  if (!ONGLETS_RESTAURES) return;
  const ids = reglageActif("ReopenTabs", true)
    ? SESSIONS.map((s) => s.idNoeud).filter((id) => !RAPIDES.has(id)) : [];
  const onglets = ids.map((id) => ({ SourceId: id, Kind: "" }));
  if (JSON.stringify(onglets) === JSON.stringify(OPTIONS.OpenTabs || [])) return;
  OPTIONS.OpenTabs = onglets;
  enregistrerOptions();
}

/** Une seule fois par lancement, coffre ouvert : déplie et rouvre les onglets. */
async function preparerDemarrage() {
  if (ONGLETS_RESTAURES || MODE_DEMO) return;
  if (reglageActif("ExpandFoldersOnStart", false)) {
    const deplier = (n) => { n.deplie = true; (n.enfants || []).forEach(deplier); };
    deplier(ETAT.arbre);
    rendreArbre($("#search").value);
  }
  const ids = reglageActif("ReopenTabs", true)
    ? (OPTIONS.OpenTabs || []).map((o) => o.SourceId) : [];
  for (const id of ids) {
    const n = trouverNoeud(id);
    if (n) await ouvrirSession(n, true, true);
  }
  ONGLETS_RESTAURES = true;
  memoriserOnglets();
}

/* --- verrouillage après inactivité --- */
let DERNIERE_ACTIVITE = Date.now();
function delaiVerrouillage() {
  const minutes = parseInt(OPTIONS.VaultLockAfter, 10);
  return minutes > 0 ? minutes * 60000 : 0;
}

async function verrouillerSiInactif() {
  const delai = delaiVerrouillage();
  if (!delai || MODE_DEMO || coffreVerrouille()) return;
  if (Date.now() - DERNIERE_ACTIVITE < delai) return;
  await verrouillerCoffre();
}

function surveillerInactivite() {
  ["mousemove", "mousedown", "keydown", "wheel", "touchstart"].forEach((type) =>
    window.addEventListener(type, () => { DERNIERE_ACTIVITE = Date.now(); },
      { capture: true, passive: true }));
  setInterval(verrouillerSiInactif, 10000);
}

/* ==================== déverrouillage du coffre ========================= */
/* --- empreinte / Windows Hello (WebAuthn + PRF) --- */
const BIO_SEL = new Uint8Array(32).fill(0x4D);   // sel fixe de dérivation

const b64enc = (tab) => btoa(String.fromCharCode(...new Uint8Array(tab)));
const b64dec = (s) => Uint8Array.from(atob(s), (c) => c.charCodeAt(0));

/** Vrai si une authentification biométrique de plateforme est disponible. */
async function bioSupportee() {
  try {
    // WebAuthn refuse une page servie sur une adresse IP.
    if (/^[\d.]+$|:/.test(location.hostname)) return false;
    return !!(window.PublicKeyCredential && window.crypto && crypto.subtle
      && await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable());
  } catch (e) { return false; }
}

/** Enrolle l'empreinte : le mot de passe est chiffré par la clé du PRF. */
async function bioEnroler(mdp) {
  const cred = await navigator.credentials.create({ publicKey: {
    challenge: crypto.getRandomValues(new Uint8Array(32)),
    rp: { name: "Moskito", id: location.hostname },
    user: {
      id: crypto.getRandomValues(new Uint8Array(16)),
      name: "moskito", displayName: "Coffre Moskito",
    },
    pubKeyCredParams: [
      { type: "public-key", alg: -7 },
      { type: "public-key", alg: -257 },
    ],
    authenticatorSelection: {
      authenticatorAttachment: "platform",
      userVerification: "required",
    },
    timeout: 60000,
    extensions: { prf: { eval: { first: BIO_SEL } } },
  }});
  const ext = cred.getClientExtensionResults();
  const prf = ext.prf && ext.prf.results && ext.prf.results.first;
  if (!prf) throw new Error("empreinte non prise en charge sur ce poste");
  const cle = await crypto.subtle.importKey(
    "raw", await crypto.subtle.digest("SHA-256", prf), "AES-GCM", false, ["encrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const blob = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv }, cle, new TextEncoder().encode(mdp));
  await apiAppel("POST", "/api/bio", {
    cred_id: b64enc(cred.rawId),
    iv: b64enc(iv),
    blob: b64enc(blob),
  });
}

/** Déverrouille avec l'empreinte : PRF → clé → mot de passe → ouverture. */
async function bioDeverrouiller() {
  const info = ETAT.bio;
  if (!info) return;
  try {
    const cred = await navigator.credentials.get({ publicKey: {
      challenge: crypto.getRandomValues(new Uint8Array(32)),
      rpId: location.hostname,
      allowCredentials: [{ type: "public-key", id: b64dec(info.cred_id) }],
      userVerification: "required",
      timeout: 60000,
      extensions: { prf: { eval: { first: BIO_SEL } } },
    }});
    const ext = cred.getClientExtensionResults();
    const prf = ext.prf && ext.prf.results && ext.prf.results.first;
    if (!prf) throw new Error("empreinte non prise en charge");
    const cle = await crypto.subtle.importKey(
      "raw", await crypto.subtle.digest("SHA-256", prf), "AES-GCM", false, ["decrypt"]);
    const clair = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: b64dec(info.iv) }, cle, b64dec(info.blob));
    const mdp = new TextDecoder().decode(clair);
    await apiAppel("POST", "/api/verrouiller", { mot_de_passe: mdp, memoriser: false });
    $("#verrou").classList.remove("open");
    await chargerEtat();
    toast("Coffre ouvert par empreinte");
  } catch (e) {
    $("#verrou-err").textContent = "Empreinte : " + (e.message || "annulée");
  }
}

/** Affiche l'écran de déverrouillage (coffre verrouillé ou à créer). */
function afficherVerrou(info) {
  const premiere = info && info.premiere_fois;
  $("#verrou-texte").textContent = premiere
    ? "Première utilisation : choisissez le mot de passe du coffre. Il protège vos connexions et identifiants."
    : "Entrez le mot de passe du coffre pour accéder à vos connexions et identifiants.";
  $("#verrou-ok").textContent = premiere ? "Créer le coffre" : "Déverrouiller";
  $("#verrou-err").textContent = "";
  $("#verrou-oublier").classList.toggle("visible", !!(info && info.memorise));
  // empreinte / Hello : bouton si déjà enrolée, sinon proposition d'enrolment
  $("#verrou-bio").style.display = "none";
  $("#verrou-bio-lbl").style.display = "none";
  bioSupportee().then((dispo) => {
    if (!dispo) return;
    if (info && info.bio) {
      $("#verrou-bio").style.display = "block";
    } else {
      $("#verrou-bio-lbl").style.display = "flex";
    }
  });
  const note = [];
  if (info && info.chemin_config) note.push("Fichier : " + info.chemin_config);
  if (info && info.mode_stockage) note.push("Stockage : " + info.mode_stockage);
  $("#verrou-note").textContent = note.join("  ·  ");
  $("#verrou").classList.add("open");
  setTimeout(() => $("#verrou-mdp").focus(), 60);
}

async function deverrouiller() {
  const mdp = $("#verrou-mdp").value;
  if (!mdp) { $("#verrou-err").textContent = "Mot de passe requis"; return; }
  try {
    const memoriser = $("#verrou-souvenir").checked;
    const rep = await apiAppel("POST", "/api/verrouiller", { mot_de_passe: mdp, memoriser });
    // Enrôlement biométrique optionnel (demandé à cette ouverture).
    if ($("#verrou-bio-activer").checked) {
      try {
        await bioEnroler(mdp);
        toast("Coffre ouvert — empreinte / Hello activée");
      } catch (e) {
        toast("Coffre ouvert — empreinte non activée : " + e.message, false);
      }
    } else {
      toast(rep.message || "Coffre ouvert");
    }
    $("#verrou").classList.remove("open");
    $("#verrou-mdp").value = "";
    await chargerEtat();
  } catch (e) {
    $("#verrou-err").textContent = e.message;
  }
}

/* ==================== séparateurs redimensionnables ===================== */
/** Applique les tailles mémorisées (largeur colonne, hauteur Propriétés). */
function appliquerTaillesPanneaux() {
  const col = document.querySelector(".col-left");
  const props = document.querySelector(".panel.props");
  const g = Number(OPTIONS.LeftPanelWidth) || 0;
  if (col && g >= 220 && g <= 640) {
    col.style.width = g + "px";
    col.style.flexBasis = g + "px";
  }
  const h = Number(OPTIONS.SessionPanelHeight) || 0;
  if (props && h >= 120) props.style.height = h + "px";
}

/** Séparateurs glissants : colonne de gauche et panneau Propriétés. */
function initialiserSeparateurs() {
  const col = document.querySelector(".col-left");
  const props = document.querySelector(".panel.props");
  const sepV = $("#split-left");
  const sepH = $("#split-props");
  if (!col || !props || !sepV || !sepH) return;
  let actif = null;

  const bouger = (ev) => {
    if (!actif) return;
    ev.preventDefault();
    if (actif === "v") {
      const g = Math.max(220, Math.min(640, Math.round(ev.clientX - col.getBoundingClientRect().left)));
      col.style.width = g + "px";
      col.style.flexBasis = g + "px";
    } else {
      const r = props.getBoundingClientRect();
      const h = Math.max(120, Math.min(window.innerHeight - 240, Math.round(r.bottom - ev.clientY)));
      props.style.height = h + "px";
    }
  };
  const lacher = () => {
    if (!actif) return;
    actif = null;
    sepV.classList.remove("actif");
    sepH.classList.remove("actif");
    const g = parseInt(col.style.width, 10);
    const h = parseInt(props.style.height, 10);
    if (g >= 220 && g <= 640) OPTIONS.LeftPanelWidth = g;
    if (h >= 120) OPTIONS.SessionPanelHeight = h;
    if (!MODE_DEMO) apiAppel("PUT", "/api/options", OPTIONS).catch(() => {});
  };
  sepV.addEventListener("mousedown", (ev) => {
    ev.preventDefault(); actif = "v"; sepV.classList.add("actif");
  });
  sepH.addEventListener("mousedown", (ev) => {
    ev.preventDefault(); actif = "h"; sepH.classList.add("actif");
  });
  window.addEventListener("mousemove", bouger);
  window.addEventListener("mouseup", lacher);
}

/* =============================== Paramètres ============================== */
const OPTIONS = {};   // objet complet renvoyé à PUT /api/options

function ouvrirParametres() {
  fermerMenus();
  remplirParametres();
  const sub = $("#set-sub");
  if (sub) sub.textContent = "Moskito " + (ETAT.version || "") + " — configuration locale";
  $("#settings").classList.add("open");
}

function fermerParametres() {
  $("#settings").classList.remove("open");
}

/** Applique les valeurs de OPTIONS aux contrôles de la page. */
function remplirParametres() {
  $$("#settings [data-opt]").forEach((ctrl) => {
    const cle = ctrl.dataset.opt;
    if (ctrl.classList.contains("rng")) {
      const px = Number(OPTIONS[cle]);
      if (px > 0) ctrl.value = Math.max(0, Math.min(100, Math.round((px - 10) / 0.22)));
    } else if (OPTIONS[cle] !== undefined) {
      poserValeurCtrl(ctrl, OPTIONS[cle]);
    }
  });
  const theme = idTheme(OPTIONS.Theme);
  $$("#settings .theme").forEach((t) =>
    t.classList.toggle("on", t.dataset.theme === theme));
  $$("#settings .rng").forEach(majApercuCurseur);
  majModeSync();
  chargerCopies();
}

/** Liste les copies de sécurité, la plus récente d'abord. */
async function chargerCopies() {
  const liste = $("#copies");
  if (!liste || MODE_DEMO) return;
  let copies;
  try { copies = await apiAppel("GET", "/api/sauvegardes"); }
  catch (err) { liste.textContent = err.message; return; }
  liste.textContent = copies.length ? "" : "Aucune copie pour l'instant.";
  for (const c of copies) {
    const ligne = document.createElement("div");
    ligne.className = "copie";
    const texte = document.createElement("span");
    texte.textContent = new Date(c.date).toLocaleString(LANGUE === "en" ? "en-GB" : "fr-FR") + " · " +
      Math.max(1, Math.round(c.taille / 1024)) + " Ko";
    const bouton = document.createElement("div");
    bouton.className = "btn ghost";
    bouton.dataset.action = "restaurer";
    bouton.textContent = "Restaurer";
    bouton.addEventListener("click", () => restaurerCopie(c.nom, texte.textContent));
    ligne.append(texte, bouton);
    liste.appendChild(ligne);
  }
}

async function restaurerCopie(nom, libelle) {
  if (!(await confirmer("Restaurer une copie",
    "Revenir à la copie du " + libelle + " ? L'état actuel est gardé à côté du coffre."))) return;
  try {
    let rep = await apiAppel("POST", "/api/sauvegardes/restaurer", { nom }, 120000);
    if (rep.mot_de_passe_requis) {
      const r = await demanderFormulaire("Mot de passe de cette copie",
        [{ nom: "mdp", label: "Mot de passe du coffre à la date de la copie", type: "password", large: true }],
        "Restaurer");
      if (!r) return;
      rep = await apiAppel("POST", "/api/sauvegardes/restaurer", { nom, mot_de_passe: r.mdp }, 120000);
      if (rep.mot_de_passe_requis) { toast("Mot de passe incorrect", false); return; }
    }
    toast(rep.message);
    await chargerEtat();
    chargerCopies();
  } catch (err) { toast("Restauration impossible : " + err.message, false); }
}

/** N'affiche que les réglages du mode de synchronisation choisi. */
function majModeSync() {
  const seg = $('#settings [data-opt="SyncMode"]');
  if (!seg) return;
  const mode = valeurCtrl(seg);
  $$("#settings [data-mode-sync]").forEach((ligne) => {
    ligne.style.display = ligne.dataset.modeSync === mode ? "" : "none";
  });
}

/** Essaie l'adresse et le jeton saisis, sans rien enregistrer. */
async function essayerSync() {
  const res = $("#sync-essai-res");
  if (MODE_DEMO) { res.textContent = "Essai indisponible en démonstration."; return; }
  res.textContent = "Essai en cours…";
  try {
    const rep = await apiAppel("POST", "/api/sync/tester", {
      url: $('#settings [data-opt="SyncServerUrl"]').value,
      jeton: $('#settings [data-opt="SyncToken"]').value,
    }, 15000);
    res.textContent = rep.message;
  } catch (err) { res.textContent = err.message; }
}

/** Recalcule l'afficheur « N px » du curseur de taille de texte. */
function majApercuCurseur() {
  $$("#settings .rng").forEach((r) => {
    r.style.setProperty("--v", r.value + "%");
    const out = r.nextElementSibling;
    if (out) out.textContent = Math.round(10 + r.value * 0.22) + " px";
  });
}

/** Lit les contrôles puis enregistre l'objet options complet. */
async function appliquerParametres() {
  $$("#settings [data-opt]").forEach((ctrl) => {
    const cle = ctrl.dataset.opt;
    if (ctrl.classList.contains("themes")) return;
    if (ctrl.classList.contains("rng")) OPTIONS[cle] = Math.round(10 + ctrl.value * 0.22);
    else OPTIONS[cle] = valeurCtrl(ctrl);
  });
  const themeSel = $("#settings .theme.on .tn");
  if (themeSel) OPTIONS.Theme = texteFr(themeSel).trim();
  if (!MODE_DEMO) {
    try { await apiAppel("PUT", "/api/options", OPTIONS); }
    catch (err) { toast("Paramètres non enregistrés : " + err.message, false); return; }
  }
  // Le jeton ne reste ni dans la page ni dans les envois suivants.
  delete OPTIONS.SyncToken;
  $('#settings [data-opt="SyncToken"]').value = "";
  appliquerApparence();
  DERNIERE_ACTIVITE = Date.now();
  memoriserOnglets();
  fermerParametres();
  if (!MODE_DEMO) await chargerEtat().catch(() => {});
  toast("Paramètres appliqués");
}

/* ====================== fichiers locaux (ouvrir / CSV) ================== */
/** Sélectionne un fichier local et lit son contenu texte → Promise<string|null>. */
function lireFichier(accept) {
  return new Promise((res) => {
    const champ = document.createElement("input");
    champ.type = "file";
    champ.accept = accept;
    champ.style.display = "none";
    document.body.appendChild(champ);
    champ.addEventListener("change", () => {
      const f = champ.files && champ.files[0];
      champ.remove();
      if (!f) { res(null); return; }
      const lecteur = new FileReader();
      lecteur.onload = () => res(String(lecteur.result));
      lecteur.onerror = () => res(null);
      lecteur.readAsText(f);
    });
    champ.click();
  });
}

/** Fichier > Ouvrir un fichier… : charge un autre coffre (`.dat`). */
async function ouvrirFichier() {
  fermerMenus();
  if (!MODE_DEMO && ETAT.modifie) {
    const ok = await confirmer("Modifications non enregistrées",
      "La configuration actuelle comporte des modifications non enregistrées. " +
      "Les remplacer en ouvrant un autre coffre ?");
    if (!ok) return;
  }
  const contenu = await lireFichier(".dat,application/octet-stream");
  if (contenu === null || contenu === "") return;
  const mdp = await demander("Ouvrir un coffre",
    "Mot de passe du coffre sélectionné :", "", "password");
  if (mdp === null) return;
  if (MODE_DEMO) { toast("Coffre chargé (démo)"); return; }
  try {
    const rep = await apiAppel("POST", "/api/ouvrir", { contenu: contenu, mot_de_passe: mdp });
    SELECTION = null;
    await chargerEtat();
    SELECTION = premiereConnexion(ETAT.arbre) || ETAT.arbre;
    remplirProps(SELECTION);
    rendreArbre($("#search").value);
    toast((rep && rep.message) || "Coffre chargé");
  } catch (err) {
    toast("Ouverture impossible : " + err.message, false);
  }
}

/** Fichier > Enregistrer sous… : écrit une copie chiffrée du coffre. */
async function enregistrerSous() {
  fermerMenus();
  const chemin = await demander("Enregistrer sous…",
    "Chemin de la copie chiffrée (le « ~ » est accepté) :",
    "~/Config/moskito-copie.dat");
  if (chemin === null) return;
  if (MODE_DEMO) { toast("Copie chiffrée écrite : " + chemin); return; }
  try {
    const rep = await apiAppel("POST", "/api/enregistrer-sous", { chemin: chemin });
    toast((rep && rep.message) || "Copie chiffrée écrite");
  } catch (err) {
    toast("Écriture impossible : " + err.message, false);
  }
}

const EXPORT_CHIFFRE = "Avec les mots de passe (fichier chiffré)";
const EXPORT_LISIBLE = "Sans mots de passe (fichier lisible)";

/** Fichier > Exporter les connexions… : confCons.xml. */
async function exporterConnexions() {
  fermerMenus();
  const v = await demanderFormulaire("Exporter les connexions", [
    { nom: "contenu", label: "Contenu", type: "select", options: [EXPORT_CHIFFRE, EXPORT_LISIBLE], valeur: EXPORT_CHIFFRE, large: true },
    { nom: "chemin", label: "Fichier (« ~ » accepté)", valeur: "~/moskito-connexions.xml", large: true },
    { nom: "mdp", label: "Mot de passe du fichier (si chiffré)", type: "password", large: true },
    { nom: "confirmation", label: "Confirmer le mot de passe", type: "password", large: true },
  ], "Exporter");
  if (v === null) return;
  const chiffre = v.contenu === EXPORT_CHIFFRE;
  if (!v.chemin) { toast("Indiquez un fichier", false); return; }
  if (chiffre && !v.mdp) { toast("Un mot de passe est nécessaire pour exporter les mots de passe", false); return; }
  if (chiffre && v.mdp !== v.confirmation) { toast("Les deux mots de passe diffèrent", false); return; }
  if (MODE_DEMO) { toast("Export écrit (démo)"); return; }
  try {
    const rep = await apiAppel("POST", "/api/exporter",
      { chemin: v.chemin, mot_de_passe: chiffre ? v.mdp : null });
    toast((rep && rep.message) || "Export écrit");
  } catch (err) {
    toast("Export impossible : " + err.message, false);
  }
}

/** Ajoute les connexions d'un fichier CSV (RDM / mRemoteNG) ou confCons.xml. */
async function importerConnexions() {
  fermerMenus();
  const contenu = await lireFichier(".csv,.xml,text/csv,text/xml,text/plain");
  if (contenu === null || contenu === "") return;
  if (MODE_DEMO) { toast("Import (démo)"); return; }
  const parent_id = SELECTION && SELECTION.dossier ? SELECTION.id : "";
  // Un confCons est du XML, ou un bloc chiffré d'un seul tenant : sans séparateur.
  const debut = contenu.replace(/^\uFEFF/, "").trimStart();
  const csv = !debut.startsWith("<") && /[,;\t]/.test(debut.split("\n")[0]);
  try {
    let rep;
    if (csv) {
      rep = await apiAppel("POST", "/api/importer-csv", { contenu, parent_id });
    } else {
      let mot_de_passe = "";
      for (;;) {
        rep = await apiAppel("POST", "/api/importer-confcons", { contenu, mot_de_passe, parent_id });
        if (!rep.mot_de_passe_requis) break;
        mot_de_passe = await demander("Fichier protégé",
          mot_de_passe ? "Mot de passe incorrect. Réessayez :" : "Mot de passe du fichier :", "", "password");
        if (mot_de_passe === null) return;
      }
    }
    await chargerEtat();
    rendreArbre($("#search").value);
    toast(rep.message || "Import terminé");
  } catch (err) {
    toast("Import impossible : " + err.message, false);
  }
}

/* ====================== actions des menus et boutons ===================== */
async function executerAction(act, objet) {
  const s = sessionCourante();
  switch (act) {
    case "Nouvelle connexion": return nouvelleConnexion(false);
    case "Nouveau dossier": return nouvelleConnexion(true);
    case "Nouvelle connexion à la racine": return nouvelleConnexion(false, ETAT.arbre);
    case "Nouveau dossier à la racine": return nouvelleConnexion(true, ETAT.arbre);
    case "Se connecter": return ouvrirSession(SELECTION, false, false);
    case "Ouvrir dans un nouvel onglet": return ouvrirSession(SELECTION, true, false);
    case "Déconnecter":
    case "Se déconnecter":
      if (s) demanderFermeture(SESSIONS.indexOf(s));
      return;
    case "Propriétés avancées":
      if (SELECTION) ouvrirAdv(SELECTION);
      return;
    case "Copier": {
      const ses = sessionCourante();
      if (ses && ses.type === "term" && selectionExiste(ses)) return copierSelection(ses);
      // pas de sélection : on copie la sortie visible du terminal
      if (ses && ses.type === "term") {
        const lignes = (ses.term ? ses.term.lignes : []).map((l) => (l.texte || []).join("").replace(/\s+$/, ""));
        if (lignes.length) return copierTexte(lignes.join("\n"));
      }
      // sinon : copier le nœud sélectionné (pour le coller ailleurs)
      if (SELECTION) return copierNoeud();
      toast("Rien à copier", false);
      return;
    }
    case "Coller": {
      const ses = sessionCourante();
      if (ses && ses.type === "term") return collerTerminal(ses);
      if (ses && ses.type === "rdp" && window.ipc && window.ipc.postMessage) {
        window.ipc.postMessage("coller");
        return;
      }
      if (PRESSE_PAPIER_NOEUD) return collerNoeud();
      toast("Le collage est disponible dans les sessions terminal", false);
      return;
    }
    case "Enregistrer":
      if (!MODE_DEMO) {
        try { await apiAppel("POST", "/api/enregistrer"); toast("Configuration enregistrée"); }
        catch (err) { toast("Enregistrer impossible : " + err.message, false); }
      } else toast("Configuration enregistrée");
      return;
    case "Ouvrir un fichier…": return ouvrirFichier();
    case "Enregistrer sous…": return enregistrerSous();
    case "Importer des connexions": return importerConnexions();
    case "Exporter les connexions": return exporterConnexions();
    case "Fichiers": return ouvrirSftp(cibleFichiers(sessionCourante(), SELECTION, trouverNoeud));
    case "Fichiers de ce nœud": return ouvrirSftp(SELECTION);
    case "Connexion rapide…": return connexionRapide(null);
    case "Rechercher…": return ouvrirPalette();
    case "Verrouiller le coffre": return verrouillerCoffre();
    case "Identifiants du coffre…": return ouvrirIdentifiants();
    case "Une seule session": return choisirPartage(1);
    case "Deux côte à côte": return choisirPartage(2);
    case "Trois côte à côte": return choisirPartage(3);
    case "Grille 2 × 2": return choisirPartage(4);
    case "Couper": return couper();
    case "Guide de démarrage": return afficherGuide();
    case "Paramètres": return ouvrirParametres();
    case "Quitter": return demanderQuitter();
    case "Plein écran": return basculerPleinEcran();
    case "Envoyer Ctrl+Alt+Suppr": return envoyerCtrlAltSuppr(s);
    case "Dupliquer": return dupliquerNoeud();
    case "Renommer": return renommerNoeud();
    case "Supprimer": return supprimerNoeud();
    case "Déplacer vers le haut": return deplacerNoeud(true);
    case "Déplacer vers le bas": return deplacerNoeud(false);
    case "Tout déplier": return basculerTout(true);
    case "Tout replier": return basculerTout(false);
    case "À propos": return afficherAPropos();
    case "Colonne de gauche": return basculerColonne();
    case "Panneau Connexions":
    case "Panneau Propriétés":
    case "Barre de métriques":
      basculerPanneau(act);
      return;
    default:
      toast("« " + act + " » : non disponible dans l'interface web", false);
  }
}

/** Masque la colonne de gauche : la session prend toute la largeur. */
function basculerColonne() {
  document.body.classList.toggle("sans-colonne");
  // les sessions se remesurent comme après un redimensionnement
  window.dispatchEvent(new Event("resize"));
}

function basculerPanneau(act) {
  if (act === "Panneau Connexions") {
    const p = $(".col-left .panel:first-child");
    if (p) p.style.display = p.style.display === "none" ? "" : "none";
  } else if (act === "Panneau Propriétés") {
    const p = $(".props");
    if (p) p.style.display = p.style.display === "none" ? "" : "none";
  } else {
    // Le menu et la fenêtre Paramètres règlent la même chose.
    OPTIONS.ShowMetricsBar = !reglageActif("ShowMetricsBar", true);
    appliquerApparence();
    if (!MODE_DEMO) apiAppel("PUT", "/api/options", OPTIONS).catch(() => {});
  }
  toast(act + " : affichage modifié");
}

/* --------------------- modifications de l'arbre ------------------------- */
function parentDeSelection() {
  if (!SELECTION) return ETAT.arbre;
  return SELECTION.dossier ? SELECTION : (trouverParent(SELECTION.id) || ETAT.arbre);
}

/** « Protocole par défaut » du dossier, ou du premier parent qui en a un. */
function protocoleDuDossier(dossier) {
  for (let d = dossier; d; d = trouverParent(d.id)) {
    const p = valParam(d, "Dossier.Protocole", "").toUpperCase();
    if (PROTOCOLES_CREATION.includes(p)) return p;
  }
  return "RDP";
}

/** Bouton « + » : connexion ou dossier, dans le dossier choisi ou à la racine. */
function menuAjout(e) {
  e.stopPropagation();
  const parent = parentDeSelection();
  const r = $("#btn-add").getBoundingClientRect();
  ouvrirCtx(r.left, r.bottom + 4, "Ajouter dans « " + parent.nom + " »", [
    { act: "Nouvelle connexion", label: "＋ Nouvelle connexion" },
    { act: "Nouveau dossier", label: "📁 Nouveau dossier" },
    ...(parent === ETAT.arbre ? []
      : [{ sep: true }, { act: "Nouveau dossier à la racine", label: "📁 Nouveau dossier à la racine" }]),
  ]);
}

/** Clic droit sous les lignes de l'arbre : on crée à la racine. */
function ctxArbreVide(e) {
  if (e.target.closest(".row")) return;
  e.preventDefault();
  ouvrirCtx(e.clientX, e.clientY, "Racine", [
    { act: "Nouvelle connexion à la racine", label: "＋ Nouvelle connexion" },
    { act: "Nouveau dossier à la racine", label: "📁 Nouveau dossier" },
  ]);
}

async function nouvelleConnexion(dossier, parentImpose) {
  const parent = parentImpose || parentDeSelection();

  // Formulaire de création : nom + type de connexion + hôte + port.
  let valeurs = { nom: dossier ? "Nouveau dossier" : "Nouvelle connexion", protocole: "RDP", hote: "", port: 3389 };
  if (!dossier) {
    const saisi = await demanderFormulaire("Nouvelle connexion", [
      { nom: "nom", label: "Nom", type: "text", valeur: "Nouvelle connexion", large: true },
      { nom: "hote", label: "Hôte ou adresse IP", type: "text", valeur: "", indice: "serveur.exemple.fr", large: true },
      { nom: "protocole", label: "Type", type: "select", valeur: protocoleDuDossier(parent), options: PROTOCOLES_CREATION },
      { nom: "port", label: "Port", type: "number", valeur: portParDefaut(protocoleDuDossier(parent)) },
    ].concat(IDENTIFIANTS.length ? [{ nom: "identifiant", label: "Identifiant du coffre", type: "select",
      valeur: "", options: choixIdentifiants("Aucun"), large: true }] : []));
    if (!saisi) return; // annulé
    valeurs = {
      nom: saisi.nom || "Nouvelle connexion",
      protocole: saisi.protocole || "RDP",
      hote: saisi.hote || "",
      port: saisi.port || portParDefaut(saisi.protocole),
      identifiant: saisi.identifiant || "",
    };
  }

  if (MODE_DEMO) {
    const nouveau = {
      id: "demo-nouveau-" + Date.now(), nom: valeurs.nom,
      dossier: dossier, protocole: dossier ? "" : valeurs.protocole,
      hote: dossier ? "" : valeurs.hote,
      port: dossier ? 0 : valeurs.port, utilisateur: "", domaine: "", mot_de_passe: "",
      description: "", deplie: true, params: {}, enfants: [],
    };
    parent.enfants = parent.enfants || [];
    parent.enfants.push(nouveau);
    parent.deplie = true;
    SELECTION = nouveau;
    rendreArbre($("#search").value);
    remplirProps(nouveau);
    toast((dossier ? "Nouveau dossier" : "Nouvelle connexion") + " créé dans " + parent.nom);
    return;
  }
  try {
    const corps = {
      parent_id: parent.id, dossier: !!dossier, nom: valeurs.nom,
      protocole: valeurs.protocole, hote: valeurs.hote, port: valeurs.port,
    };
    const rep = await apiAppel("POST", "/api/arbre/ajouter", corps);
    await chargerEtat();
    if (rep && rep.noeud) {
      const n = trouverNoeud(rep.noeud.id);
      if (n) {
        if (valeurs.identifiant) {
          await apiAppel("PUT", "/api/noeud",
            Object.assign(corpsNoeud(n), { identifiant: valeurs.identifiant }));
          await apiAppel("POST", "/api/enregistrer");
          await chargerEtat();
        }
        SELECTION = trouverNoeud(rep.noeud.id) || n;
        remplirProps(SELECTION);
      }
    }
    rendreArbre($("#search").value);
    toast((dossier ? "Nouveau dossier" : "Nouvelle connexion") + " créé dans " + parent.nom);
  } catch (err) {
    toast("Création impossible : " + err.message, false);
  }
}

async function renommerNoeud() {
  const n = SELECTION;
  if (!n) return;
  const nom = await demander("Renommer", "Nouveau nom pour « " + n.nom + " » :", n.nom);
  if (!nom) return;
  if (MODE_DEMO) {
    n.nom = nom;
    rendreArbre($("#search").value);
    remplirProps(n);
    toast("Renommé en " + nom);
    return;
  }
  try {
    await apiAppel("POST", "/api/arbre/renommer", { id: n.id, nom: nom });
    n.nom = nom;
    rendreArbre($("#search").value);
    remplirProps(n);
    toast("Renommé en " + nom);
  } catch (err) {
    toast("Renommage impossible : " + err.message, false);
  }
}

async function supprimerNoeud() {
  const n = SELECTION;
  if (!n) return;
  const ok = await confirmer("Supprimer", "Supprimer définitivement « " + n.nom + " » ?");
  if (!ok) return;
  if (MODE_DEMO) {
    const parent = trouverParent(n.id);
    if (parent) parent.enfants = (parent.enfants || []).filter((c) => c.id !== n.id);
    SELECTION = premiereConnexion(ETAT.arbre);
    rendreArbre($("#search").value);
    if (SELECTION) remplirProps(SELECTION);
    toast("« " + n.nom + " » supprimé");
    return;
  }
  try {
    await apiAppel("POST", "/api/arbre/supprimer", { id: n.id });
    SELECTION = null;
    await chargerEtat();
    SELECTION = premiereConnexion(ETAT.arbre) || ETAT.arbre;
    remplirProps(SELECTION);
    rendreArbre($("#search").value);
    toast("« " + n.nom + " » supprimé");
  } catch (err) {
    toast("Suppression impossible : " + err.message, false);
  }
}

async function dupliquerNoeud() {
  const n = SELECTION;
  if (!n || n.dossier) return;
  if (MODE_DEMO) {
    const parent = trouverParent(n.id) || ETAT.arbre;
    const copie = JSON.parse(JSON.stringify(n));
    copie.id = "demo-copie-" + Date.now();
    copie.nom = n.nom + " (copie)";
    parent.enfants.splice(parent.enfants.indexOf(n) + 1, 0, copie);
    SELECTION = copie;
    rendreArbre($("#search").value);
    remplirProps(copie);
    toast("Connexion dupliquée");
    return;
  }
  try {
    const rep = await apiAppel("POST", "/api/arbre/dupliquer", { id: n.id });
    await chargerEtat();
    if (rep && rep.noeud) {
      const c = trouverNoeud(rep.noeud.id);
      if (c) { SELECTION = c; remplirProps(c); }
    }
    rendreArbre($("#search").value);
    toast("Connexion dupliquée");
  } catch (err) {
    toast("Duplication impossible : " + err.message, false);
  }
}

/* ===================== copier / couper / coller un nœud ================= */
let PRESSE_PAPIER_NOEUD = null;   // { id, nom, couper }

/** Édition > Couper : l'élément reste en place jusqu'au collage. */
function couper() {
  const ses = sessionCourante();
  if (ses && ses.type === "term" && selectionExiste(ses)) {
    copierSelection(ses);
    return;
  }
  const n = SELECTION;
  if (!n || n === ETAT.arbre) { toast("Rien à couper", false); return; }
  PRESSE_PAPIER_NOEUD = { id: n.id, nom: n.nom, couper: true };
  toast("« " + n.nom + " » coupé — collez-le dans un dossier");
}

/** Copie le nœud sélectionné dans le presse-papier interne. */
function copierNoeud() {
  const n = SELECTION;
  if (!n || n === ETAT.arbre) return;
  PRESSE_PAPIER_NOEUD = { id: n.id, nom: n.nom, couper: false };
  toast("« " + n.nom + " » copié — collez dans un dossier");
}

/** Colle dans le dossier sélectionné : déplace si coupé, duplique si copié. */
async function collerNoeud() {
  const pp = PRESSE_PAPIER_NOEUD;
  if (!pp) return;
  const parent = parentDeSelection();
  const source = trouverNoeud(pp.id);
  if (!source) { PRESSE_PAPIER_NOEUD = null; toast("L'élément n'existe plus", false); return; }
  if (pp.couper) {
    if (contient(source, parent.id)) {
      toast("Un dossier ne peut pas être déplacé dans lui-même", false);
      return;
    }
    PRESSE_PAPIER_NOEUD = null;
    return deposerNoeud(source, { parent: parent, avant: null });
  }
  let id = "demo-" + Math.random().toString(36).slice(2, 10);
  if (MODE_DEMO) {
    const copie = JSON.parse(JSON.stringify(source));
    const reid = (x) => { x.id = id + "-" + Math.random().toString(36).slice(2, 8); (x.enfants || []).forEach(reid); };
    reid(copie);
    copie.id = id;
    parent.enfants.push(copie);
  } else {
    try {
      id = (await apiAppel("POST", "/api/arbre/copier", { id: pp.id, parent_id: parent.id })).id;
      await chargerEtat();
    } catch (err) {
      toast("Collage impossible : " + err.message, false);
      return;
    }
  }
  const c = trouverNoeud(id);
  if (c) { SELECTION = c; remplirProps(c); }
  rendreArbre($("#search").value);
  toast("Collé dans " + parent.nom);
}

/** Paramètres ▸ Maintenance : restaure les valeurs d'usine (connexions gardées). */
async function reinitialiserReglages() {
  const ok = await confirmer("Réinitialiser les réglages",
    "Restaurer les valeurs d'usine ? Les connexions du coffre sont conservées.");
  if (!ok) return;
  if (MODE_DEMO) { toast("Réglages réinitialisés (démo)"); return; }
  try {
    const rep = await apiAppel("POST", "/api/options/reinitialiser");
    await chargerEtat();
    remplirParametres();
    appliquerApparence();
    toast((rep && rep.message) || "Réglages réinitialisés");
  } catch (err) {
    toast("Réinitialisation impossible : " + err.message, false);
  }
}

/** Aide > Guide de démarrage : les grands repères en un écran. */
function afficherGuide() {
  fermerMenus();
  ouvrirInfo("Guide de démarrage",
    "1. « ＋ » dans Connexions crée votre première connexion.\n" +
    "2. Double-cliquez dessus (ou Entrée) pour démarrer la session.\n" +
    "3. Saisissez les identifiants une fois : ils sont gardés dans le coffre chiffré.\n" +
    "4. Paramètres ▸ Apparence change le thème ; les panneaux sont redimensionnables.\n" +
    "5. Paramètres ▸ Synchronisation partage la configuration entre vos machines.\n\n" +
    "Raccourcis : Ctrl+N nouvelle connexion · Ctrl+O ouvrir un coffre ·\n" +
    "Ctrl+S enregistrer · F2 renommer · Suppr supprimer · F11 plein écran ·\n" +
    "Ctrl+Maj+L masquer la colonne de gauche.");
}

async function deplacerNoeud(versLeHaut) {
  const n = SELECTION;
  if (!n) return;
  if (MODE_DEMO) {
    const parent = trouverParent(n.id);
    if (parent) {
      const i = parent.enfants.indexOf(n);
      const j = versLeHaut ? i - 1 : i + 1;
      if (j >= 0 && j < parent.enfants.length) {
        parent.enfants.splice(i, 1);
        parent.enfants.splice(j, 0, n);
      }
    }
    rendreArbre($("#search").value);
    toast(versLeHaut ? "Déplacé vers le haut" : "Déplacé vers le bas");
    return;
  }
  try {
    await apiAppel("POST", "/api/arbre/deplacer", { id: n.id, vers_le_haut: versLeHaut });
    await chargerEtat();
    rendreArbre($("#search").value);
    toast(versLeHaut ? "Déplacé vers le haut" : "Déplacé vers le bas");
  } catch (err) {
    toast("Déplacement impossible : " + err.message, false);
  }
}

function basculerTout(deplier) {
  const parcourir = (n) => {
    if (n.dossier && n.deplie !== deplier) {
      n.deplie = deplier;
      if (!MODE_DEMO) apiAppel("POST", "/api/arbre/deplier", { id: n.id, ouvert: deplier }).catch(() => {});
    }
    (n.enfants || []).forEach(parcourir);
  };
  (ETAT.arbre.enfants || []).forEach(parcourir);
  rendreArbre($("#search").value);
}

async function afficherAPropos() {
  let info = { version: ETAT.version, chemin_config: ETAT.chemin_config, version_confcons: "—" };
  if (!MODE_DEMO) {
    try { info = await apiAppel("GET", "/api/apropos"); } catch (e) { /* valeurs locales */ }
  } else {
    info.version_confcons = "2.5–2.9";
  }
  ouvrirInfo("À propos de Moskito",
    "Version " + info.version + " — format confCons " + (info.version_confcons || "—") +
    "\nConfiguration : " + (info.chemin_config || "—") +
    "\nLogiciel libre sous licence GPL v2 ou ultérieure ; les paquets publiés suivent la GPL v3.");
}

/* =========================== plein écran / fenêtre ======================= */
/** Fenêtre agrandie : l'interface va jusqu'aux bords de l'écran. */
function marquerAgrandie() {
  document.body.classList.toggle("agrandie",
    window.innerWidth >= screen.availWidth - 8 && window.innerHeight >= screen.availHeight - 8);
}
window.addEventListener("resize", marquerAgrandie);
marquerAgrandie();

function basculerPleinEcran() {
  // Fenêtre native (webview) : le plein écran est piloté par la fenêtre.
  if (window.ipc && window.ipc.postMessage) {
    // La fenêtre sait si elle est agrandie : elle choisit le sens.
    window.ipc.postMessage("basculer");
    return;
  }
  if (document.fullscreenElement) {
    document.exitFullscreen();
    return;
  }
  if (document.body.classList.contains("windowed")) {
    document.body.classList.remove("windowed");
    return;
  }
  const p = document.documentElement.requestFullscreen && document.documentElement.requestFullscreen();
  if (p && p.catch) {
    p.catch(() => document.body.classList.add("windowed"));   // repli : cadre « fenêtre »
  } else {
    document.body.classList.add("windowed");
  }
}

/* ======================== fermeture de l'application ===================== */
function demanderQuitter() {
  ouvrirModal("Quitter Moskito",
    "Les modifications seront enregistrées. Quitter l'application ?",
    async () => {
      // L'enregistrement automatique a jusqu'à 2 s de retard (rien à écrire
      // tant que le coffre est verrouillé).
      if (!MODE_DEMO && !$("#verrou").classList.contains("open")) {
        try { await apiAppel("POST", "/api/enregistrer"); }
        catch (err) { toast("Fermeture annulée : " + err.message, false); return; }
      }
      if (window.ipc && window.ipc.postMessage) {
        window.ipc.postMessage("fermer");   // ferme la fenêtre native
      } else if (!MODE_DEMO) {
        try { await apiAppel("POST", "/api/fermer"); } catch (e) { /* le serveur se ferme */ }
      }
      $("#quit-screen").classList.add("open");
    });
}

/* ====================== terminal de démonstration ======================== */
/* Saisie interactive du gabarit (mode hors serveur) : « exit » ferme l'onglet. */
function demoTerminalTouche(s, e) {
  if (document.activeElement && document.activeElement.tagName === "INPUT") return;
  if (!s.demoLigne) s.demoLigne = "";
  const aff = $(".term-line", s.vue);
  if (e.key === "Enter") {
    const cmd = s.demoLigne.trim();
    const lignes = $(".term-lines", s.vue);
    const echo = document.createElement("div");
    echo.innerHTML = `<span class="p">${echapper((s.utilisateur || "user-demo") + "@" + (s.hote || "demo-serveur"))}</span>` +
      `<span class="d">:</span><span class="c">~</span><span class="d">$</span> ${echapper(cmd)}`;
    lignes.appendChild(echo);
    if (cmd === "exit" || cmd === "logout") {
      fermerAuto(s, "exit");
      return;
    }
    const out = document.createElement("div");
    out.innerHTML = `<span class="d">demo : « ${echapper(cmd)} » — commande de démonstration</span>`;
    lignes.appendChild(out);
    s.demoLigne = "";
    if (aff) aff.textContent = "";
    e.preventDefault();
    return;
  }
  if (e.key === "Backspace") s.demoLigne = s.demoLigne.slice(0, -1);
  else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) s.demoLigne += e.key;
  else return;
  e.preventDefault();
  if (aff) aff.textContent = s.demoLigne;
}

/* ================================ raccourcis ============================= */
function raccourcisGeneraux(e) {
  if (e.key === "F11") { e.preventDefault(); basculerPleinEcran(); return true; }
  if (e.ctrlKey && (e.key === "n" || e.key === "N")) { e.preventDefault(); nouvelleConnexion(false); return true; }
  if (e.ctrlKey && (e.key === "o" || e.key === "O")) { e.preventDefault(); ouvrirFichier(); return true; }
  if (e.ctrlKey && (e.key === "x" || e.key === "X")) { e.preventDefault(); couper(); return true; }
  if (e.ctrlKey && (e.key === "s" || e.key === "S")) { e.preventDefault(); executerAction("Enregistrer"); return true; }
  if (e.ctrlKey && (e.key === "q" || e.key === "Q")) { e.preventDefault(); demanderQuitter(); return true; }
  if (e.key === "F2" && SELECTION) { e.preventDefault(); renommerNoeud(); return true; }
  if (e.key === "Delete" && SELECTION) { e.preventDefault(); supprimerNoeud(); return true; }
  if (e.key === "Enter" && SELECTION && !SELECTION.dossier) { e.preventDefault(); ouvrirSession(SELECTION, false, false); return true; }
  if (e.altKey && e.key === "Enter" && SELECTION) { e.preventDefault(); ouvrirAdv(SELECTION); return true; }
  return false;
}

/* =========================== câblage de l'interface ===================== */
function demarrerInterface() {
  // --- menu contextuel (créé dynamiquement, comme dans la maquette) ---
  if (!$("#ctx")) {
    const ctx = document.createElement("div");
    ctx.className = "ctx";
    ctx.id = "ctx";
    document.body.appendChild(ctx);
  }

  // --- barre supérieure : menus déroulants ---
  $$("#menu > span").forEach((sp) => {
    sp.addEventListener("click", (e) => {
      e.stopPropagation();
      const ouvert = $("#dd-" + sp.dataset.menu).classList.contains("open");
      fermerMenus();
      if (!ouvert) ouvrirMenu(sp);
    });
    sp.addEventListener("mouseenter", () => {
      if ($("#menu .dropdown.open")) { fermerMenus(); ouvrirMenu(sp); }
    });
  });
  document.addEventListener("click", fermerMenus);
  $$(".dropdown .item").forEach((it) => {
    it.addEventListener("click", () => { fermerMenus(); executerAction(it.dataset.act); });
  });
  $$(".ic[data-act]").forEach((ic) => {
    ic.addEventListener("click", () => executerAction(ic.dataset.act));
  });

  // --- recherche ---
  $("#search").addEventListener("input", (e) => rendreArbre(e.target.value));

  // --- panneau Propriétés ---
  $("#btn-save").addEventListener("click", enregistrerProps);
  for (const type of ["input", "change"]) {
    document.querySelector(".panel.props").addEventListener(type, () => marquerModifie(true));
  }
  $("#btn-reset").addEventListener("click", reinitialiserProps);
  $("#adv-btn").addEventListener("click", () => { if (SELECTION) ouvrirAdv(SELECTION); });
  $("#btn-add").addEventListener("click", menuAjout);
  $("#tree").addEventListener("contextmenu", ctxArbreVide);

  // Clic droit DANS la session : jamais de menu — en RDP il est transmis au
  // bureau distant, en terminal il colle (comportement attendu d'un terminal).
  $("#session").addEventListener("contextmenu", (e) => {
    e.preventDefault();
    const s = sessionCourante();
    if (s && s.type === "term") collerTerminal(s);
  });

  // --- synchro ---
  $("#sync").addEventListener("click", (e) => {
    e.stopPropagation();
    $("#sync-panel").classList.toggle("open");
    $("#ctx").classList.remove("open");
    chargerSync();
    setTimeout(() => {
      const dismiss = () => { $("#sync-panel").classList.remove("open"); document.removeEventListener("click", dismiss); };
      document.addEventListener("click", dismiss);
    }, 0);
  });
  $("#sync-essai").addEventListener("click", essayerSync);
  $("#sync-pousser").addEventListener("click", (e) => {
    e.stopPropagation();
    syncAction("/api/sync/pousser", "Poussée");
  });
  $("#sync-importer").addEventListener("click", (e) => {
    e.stopPropagation();
    syncAction("/api/sync/importer", "Import");
  });
  $("#sync-imposer").addEventListener("click", async (e) => {
    e.stopPropagation();
    if (await confirmer("Renvoyer la version de ce poste",
      "La version du serveur sera remplacée par celle de ce poste. Une copie de celle du serveur est d'abord gardée ici. Continuer ?")) {
      syncAction("/api/sync/imposer", "Envoi");
    }
  });

  // --- Paramètres ---
  $("#set-close").addEventListener("click", fermerParametres);
  $("#set-cancel").addEventListener("click", fermerParametres);
  $("#set-ok").addEventListener("click", appliquerParametres);
  $$("#set-rail .set-item").forEach((it) => {
    it.addEventListener("click", () => {
      $$("#set-rail .set-item").forEach((x) => x.classList.remove("active"));
      it.classList.add("active");
      const page = it.dataset.page;
      $$(".set-page").forEach((pg) => pg.classList.toggle("active", pg.dataset.page === page));
      $("#set-main").scrollTop = 0;
    });
  });

  // --- Propriétés avancées ---
  $("#adv-close").addEventListener("click", fermerAdv);
  $("#adv-cancel").addEventListener("click", fermerAdv);
  $("#adv-ok").addEventListener("click", appliquerAdv);

  // --- interrupteurs, segments, thèmes, listes ---
  document.addEventListener("click", (e) => {
    const sel = e.target.closest(".sel[data-opts]");
    if (sel) { e.stopPropagation(); ouvrirListe(sel); return; }
    const sw = e.target.closest("[data-sw]");
    if (sw) {
      sw.classList.toggle("on");
      toast(sw.classList.contains("on") ? "Option activée" : "Option désactivée");
      return;
    }
    const seg = e.target.closest(".seg div");
    if (seg) {
      Array.from(seg.parentElement.children).forEach((d) => d.classList.remove("on"));
      seg.classList.add("on");
      majModeSync();
      return;
    }
    const th = e.target.closest(".theme");
    if (th) {
      const id = appliquerTheme(th.dataset.theme);
      OPTIONS.Theme = texteFr(th.querySelector(".tn")).trim();
      if (!MODE_DEMO) apiAppel("PUT", "/api/options", OPTIONS).catch(() => {});
      toast("Thème appliqué : " + texteFr(th.querySelector(".tn")));
      return;
    }
    const bouton = e.target.closest(".set-main .btn.ghost, .adv-main .btn.ghost");
    if (bouton && !bouton.dataset.action) toast("« " + bouton.textContent.trim() + " » : non disponible dans l'interface web", false);
  });

  // curseurs de la page Paramètres
  $$(".rng").forEach((r) => r.addEventListener("input", majApercuCurseur));

  // boutons d'action de la page Paramètres
  $$("[data-action]").forEach((b) => b.addEventListener("click", () => {
    const a = b.dataset.action;
    if (a === "exporter") return exporterConnexions();
    else if (a === "importer") return importerConnexions();
    else if (a === "reinitialiser") return reinitialiserReglages();
    else if (a === "vider-cache") return syncAction("/api/sync/vider-cache", "Vidage du cache");
  }));

  // --- clavier global ---
  document.addEventListener("keydown", (e) => {
    // dialogue modal : Entrée = Oui, Échap = Non
    if ($("#modal").classList.contains("open")) {
      if (e.key === "Enter") { e.preventDefault(); $("#modal-yes").click(); }
      else if (e.key === "Escape") { e.preventDefault(); $("#modal-no").click(); }
      return;
    }
    if (e.key === "Escape" && uneSuperpositionOuverte()) {
      e.preventDefault();
      fermerSuperpositions();
      return;
    }
    if (e.key === "F11") { e.preventDefault(); basculerPleinEcran(); return; }
    // Avant l'envoi au poste distant : le raccourci vaut aussi en session.
    if (e.ctrlKey && e.shiftKey && e.code === "KeyL") { e.preventDefault(); basculerColonne(); return; }
    const dansChamp = e.target.closest("input, textarea, select");
    if (dansChamp || coffreVerrouille()) return;
    if (toucheDeBoutonVue(e)) return;
    if ($("#settings").classList.contains("open") || $("#adv").classList.contains("open")) return;

    // les sessions captent le clavier : aucune touche ne leur est volée
    const s = sessionCourante();
    if (s && s.type === "term") {
      // Copier / coller : Ctrl+Maj+C/V, Maj+Ins — et Ctrl+C copie quand une
      // sélection existe (sinon il reste le SIGINT du shell).
      const ctrl = e.ctrlKey || e.metaKey;
      if (ctrl && e.shiftKey && (e.key === "C" || e.key === "c")) {
        e.preventDefault(); copierSelection(s); return;
      }
      if (ctrl && e.shiftKey && (e.key === "V" || e.key === "v")) {
        e.preventDefault(); collerTerminal(s); return;
      }
      if (e.shiftKey && e.key === "Insert") {
        e.preventDefault(); collerTerminal(s); return;
      }
      if (ctrl && !e.shiftKey && (e.key === "c" || e.key === "C") && selectionExiste(s)) {
        e.preventDefault(); copierSelection(s); return;
      }
      const data = encoderClavier(e);
      if (data !== null) {
        e.preventDefault();
        envoyerJSON(s, { t: "saisie", data: data });
      }
      return;
    }
    if (s && s.type === "rdp") {
      if ((e.code && SCAN[e.code] !== undefined) || (e.key && e.key.length === 1)) {
        e.preventDefault();
        toucheRdp(s, e, true);
      }
      return;
    }
    if (s && s.type === "demo-term") {
      demoTerminalTouche(s, e);
      return;
    }
    raccourcisGeneraux(e);
  });

  document.addEventListener("keyup", (e) => {
    const s = sessionCourante();
    if (s && s.type === "rdp" && e.code && SCAN[e.code] !== undefined) {
      toucheRdp(s, e, false);
    }
  });

  // --- collage dans le terminal ---
  document.addEventListener("paste", (e) => {
    if (!collageVersSession(e.target)) return;
    const s = sessionCourante();
    if (!s || s.type !== "term") return;
    const txt = e.clipboardData && e.clipboardData.getData("text");
    if (txt) {
      e.preventDefault();
      envoyerJSON(s, { t: "saisie", data: txt });
    }
  });

  // --- déverrouillage du coffre ---
  $("#verrou-ok").addEventListener("click", deverrouiller);
  $("#verrou-bio").addEventListener("click", bioDeverrouiller);
  $("#verrou-oublier-lien").addEventListener("click", async (e) => {
    e.preventDefault();
    try {
      await apiAppel("POST", "/api/oublier");
      toast("Mémorisation effacée sur ce poste");
      $("#verrou-oublier").classList.remove("visible");
    } catch (err) { /* ignoré */ }
  });
  $("#verrou-mdp").addEventListener("keydown", (e) => {
    if (e.key === "Enter") deverrouiller();
    e.stopPropagation();
  });

  // --- séparateurs redimensionnables ---
  initialiserSeparateurs();

  // --- barre de titre : glisser la fenêtre native, minimiser ---
  // Le glissement ne part qu'au premier mouvement : lancé dès l'appui, il
  // confisque la souris et le double-clic n'arrive jamais.
  const barre = document.querySelector(".topbar");
  const horsBoutons = (e) => !e.target.closest(".ic, .menu > span, .dropdown, .win-controls");
  let appui = null;
  barre.addEventListener("mousedown", (e) => {
    appui = e.button === 0 && horsBoutons(e) ? { x: e.clientX, y: e.clientY } : null;
  });
  window.addEventListener("mouseup", () => { appui = null; });
  window.addEventListener("mousemove", (e) => {
    if (!appui || !(e.buttons & 1) || !window.ipc || !window.ipc.postMessage) return;
    if (Math.abs(e.clientX - appui.x) + Math.abs(e.clientY - appui.y) < 5) return;
    appui = null;
    window.ipc.postMessage("drag");
  });
  barre.addEventListener("dblclick", (e) => {
    if (e.button === 0 && horsBoutons(e)) basculerPleinEcran();
  });
  $("#btn-min").addEventListener("click", () => {
    if (window.ipc && window.ipc.postMessage) window.ipc.postMessage("reduire");
  });
  if (window.ipc && window.ipc.postMessage) {
    document.body.classList.add("natif");
    $$("[data-bord]").forEach((el) => el.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      window.ipc.postMessage("redimensionner:" + el.dataset.bord);
    }));
  }

  // --- contrôles de fenêtre ---
  $("#btn-fullscreen").addEventListener("click", basculerPleinEcran);
  $("#btn-quit").addEventListener("click", demanderQuitter);
  $("#btn-relaunch").addEventListener("click", () => location.reload());
  document.addEventListener("fullscreenchange", () => {
    $("#btn-fullscreen").title = document.fullscreenElement ? "Mode fenêtre" : "Plein écran";
  });

  // --- horloge des bureaux de démonstration + compteurs ---
  // Suit la synchronisation : un coffre reçu doit apparaître dans l'arbre.
  if (!MODE_DEMO) setInterval(() => { if ((OPTIONS.SyncMode || "Off") !== "Off") chargerSync(); }, 5000);
  setInterval(() => {
    $$(".session .clock").forEach((c) => {
      const d = new Date();
      c.textContent = String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
    });
  }, 10000);
  setInterval(() => {
    const s = sessionCourante();
    if (s && !MODE_DEMO) {
      majMetriques();
      s.dernierDebit = s.octets;   // fenêtre de mesure du débit : 5 s
    }
  }, 5000);
}

/* ================================= démarrage ============================= */
async function chargerEtat() {
  const e = await apiAppel("GET", "/api/etat");
  if (!e || !e.arbre) throw new Error("état incomplet");
  ETAT.version = e.version || ETAT.version;
  ETAT.chemin_config = e.chemin_config || ETAT.chemin_config;
  ETAT.arbre = e.arbre;
  Object.assign(OPTIONS, e.options || {});
  appliquerTheme(OPTIONS.Theme);
  appliquerApparence();
  $("#coffre-renforcer-ligne").style.display = e.coffre_ancien ? "" : "none";
  if (e.verrouille) {
    afficherVerrou(e);
    return;
  }
  $("#verrou").classList.remove("open");
  appliquerTaillesPanneaux();
  await chargerIdentifiants().catch(() => {});
  // Une sélection rechargée garde sa saisie en cours ; après un verrouillage,
  // ou si elle n'existe plus, le panneau des propriétés est rempli à nouveau.
  const voulu = REPRISE || (SELECTION && SELECTION.id);
  if (voulu) {
    const retrouve = trouverNoeud(voulu);
    if (retrouve && !REPRISE) SELECTION = retrouve;
    else remplirProps(retrouve || premiereConnexion(ETAT.arbre) || ETAT.arbre);
    REPRISE = null;
  }
  rendreArbre($("#search").value);
  $("#version").textContent = ETAT.version;
  await preparerDemarrage();
  // Retour après verrouillage : les vues restées ouvertes sont remesurées.
  if (SESSIONS.length) activerSession(Math.max(ONGLET_ACTIF, 0));
}

async function demarrer() {
  try {
    await chargerEtat();
  } catch (err) {
    // API injoignable : mode démonstration (aperçus, ouverture hors serveur)
    MODE_DEMO = true;
    document.body.classList.add("demo");
    ETAT = {
      version: "démo", chemin_config: "~/Config/connections.xml",
      arbre: demoArbre(), options: Object.assign({}, OPTIONS_DEMO),
    };
    Object.assign(OPTIONS, ETAT.options);
  }

  rendreArbre();
  $("#version").textContent = ETAT.version;

  // sélection initiale : première connexion de l'arbre
  const premiere = premiereConnexion(ETAT.arbre);
  if (premiere) remplirProps(premiere);
  else remplirProps(ETAT.arbre);

  if (MODE_DEMO) {
    // la maquette démarre avec deux onglets de démonstration
    const a = premiereConnexion(ETAT.arbre, "RDP");
    const b = premiereConnexion(ETAT.arbre, "SSH");
    if (a) await ouvrirSession(a, true, true);
    if (b) await ouvrirSession(b, true, true);
  }
  activerSession(0);

  majMetriques();
  chargerSync();

  if (location.hash === "#parametres") ouvrirParametres();
  if (location.hash === "#avancees" && SELECTION) ouvrirAdv(SELECTION);
}

demarrerInterface();
initialiserFichiers();
initialiserOutils();
brancherIdentifiants();
surveillerInactivite();
demarrer();
