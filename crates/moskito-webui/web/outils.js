/* ================= verrou, palette, connexion rapide, vues ============== */

/* --- verrouillage : les sessions continuent --- */

function coffreVerrouille() { return $("#verrou").classList.contains("open"); }

async function verrouillerCoffre() {
  if (MODE_DEMO) { toast("Indisponible en démonstration", false); return; }
  if (coffreVerrouille()) return;
  try { await apiAppel("POST", "/api/coffre/fermer", undefined, 60000); }
  catch (err) { toast("Verrouillage impossible : " + err.message, false); return; }
  await apresVerrouillage();
}

/** Efface de l'écran tout ce qui vient du coffre, sans toucher aux sessions. */
async function apresVerrouillage() {
  fermerSuperpositions();
  fermerPalette();
  // Seul l'identifiant survit : la sélection revient à la réouverture.
  REPRISE = SELECTION ? SELECTION.id : REPRISE;
  SELECTION = null;
  $("#tree").innerHTML = "";
  $$(".props input").forEach((c) => { c.value = ""; });
  IDENTIFIANTS = [];
  $("#f-ident").innerHTML = "";
  if (document.activeElement) document.activeElement.blur();
  await chargerEtat();
}

/** Le coffre a pu se fermer sans la page : verrouillage du poste. */
function surveillerVerrou() {
  setInterval(async () => {
    if (MODE_DEMO || coffreVerrouille()) return;
    try {
      const rep = await apiAppel("GET", "/api/verrou");
      if (rep.verrouille && !coffreVerrouille()) await apresVerrouillage();
    } catch (e) { /* application en cours de fermeture */ }
  }, 2000);
}

/* --- connexion rapide : rien n'est enregistré --- */

const RAPIDES = new Map();   // identifiant → nœud, le temps du lancement

/** « ssh user@hôte:port », « telnet hôte 2323 », « rdp domaine\user@hôte ». */
function lireConnexionRapide(texte) {
  let t = texte.trim();
  let protocole = "";
  const m = t.match(/^(ssh|telnet|rdp)(:\/\/|\s+)/i);
  if (m) { protocole = m[1].toLowerCase(); t = t.slice(m[0].length).trim(); }
  t = t.replace(/\/+$/, "");
  let utilisateur = "";
  const arobase = t.lastIndexOf("@");
  if (arobase >= 0) { utilisateur = t.slice(0, arobase); t = t.slice(arobase + 1); }
  let hote = t;
  let port = 0;
  const p = t.match(/^\[([^\]]+)\](?::(\d+))?$/) || t.match(/^([^:\s]+)(?::|\s+)(\d+)$/);
  if (p) { hote = p[1]; port = p[2] ? Number(p[2]) : 0; }
  if (!hote || /\s/.test(hote) || port > 65535) return null;
  // Sans protocole ni « @ », un simple mot reste une recherche.
  if (!protocole && arobase < 0 && !port && !/^[\w-]+(\.[\w-]+)+$/.test(hote)) return null;
  if (!protocole) protocole = port === 3389 ? "rdp" : port === 23 ? "telnet" : "ssh";
  let domaine = "";
  const barre = utilisateur.indexOf("\\");
  if (barre >= 0) { domaine = utilisateur.slice(0, barre); utilisateur = utilisateur.slice(barre + 1); }
  return { protocole, hote, port, utilisateur, domaine };
}

async function connexionRapide(d) {
  if (MODE_DEMO) { toast("Indisponible en démonstration", false); return; }
  let demande = d;
  if (!d || d.protocole !== "telnet") {
    const champs = [];
    if (!d) {
      champs.push({ nom: "protocole", label: "Protocole", type: "select", valeur: "ssh", options: ["ssh", "rdp", "telnet"] });
      champs.push({ nom: "port", label: "Port", type: "number", valeur: "" , indice: "par défaut" });
      champs.push({ nom: "hote", label: "Hôte", large: true });
    }
    if (IDENTIFIANTS.length) {
      champs.push({ nom: "identifiant", label: "Identifiant du coffre", type: "select", valeur: "",
        options: choixIdentifiants(), large: true });
    }
    champs.push({ nom: "utilisateur", label: "Utilisateur", valeur: d ? d.utilisateur : "" });
    champs.push({ nom: "mot_de_passe", label: "Mot de passe", type: "password" });
    if (!d || d.protocole === "rdp") champs.push({ nom: "domaine", label: "Domaine (RDP)", valeur: d ? d.domaine : "", large: true });
    const r = await demanderFormulaire("Connexion rapide", champs, "Connecter");
    if (!r) return;
    demande = { ...(d || {}), ...r };
    demande.port = demande.port || 0;
  }
  try {
    const rep = await apiAppel("POST", "/api/sessions/rapide", demande);
    RAPIDES.set(rep.noeud.id, rep.noeud);
    await ouvrirSession(rep.noeud, true, false);
  } catch (err) { toast("Connexion impossible : " + err.message, false); }
}

/* --- palette (Ctrl+K) --- */

let PALETTE = { choix: [], rang: 0 };

/** Toutes les connexions de l'arbre, avec le chemin de leur dossier. */
function connexionsAPlat(noeud, chemin, sortie) {
  for (const n of noeud.enfants || []) {
    if (n.dossier) connexionsAPlat(n, chemin.concat(n.nom), sortie);
    else sortie.push({ n, dossier: chemin.join(" / ") });
  }
  return sortie;
}

/** Chaque mot saisi doit se retrouver dans le texte. */
function correspondTout(texte, saisie) {
  const t = texte.toLowerCase();
  return saisie.toLowerCase().split(/\s+/).every((mot) => t.includes(mot));
}

function commandesPalette() {
  const c = [
    ["Connexion rapide…", () => connexionRapide(null)],
    ["Nouvelle connexion", () => executerAction("Nouvelle connexion")],
    ["Nouveau dossier", () => executerAction("Nouveau dossier")],
    ["Fichiers de la session affichée", () => executerAction("Fichiers")],
    ["Verrouiller le coffre", verrouillerCoffre],
    ["Identifiants du coffre", () => ouvrirIdentifiants()],
    ["Paramètres", ouvrirParametres],
    ["Importer des connexions", () => executerAction("Importer des connexions")],
    ["Exporter les connexions", () => executerAction("Exporter les connexions")],
    ["Affichage : une seule session", () => choisirPartage(1)],
    ["Affichage : deux sessions côte à côte", () => choisirPartage(2)],
    ["Affichage : trois sessions côte à côte", () => choisirPartage(3)],
    ["Affichage : grille 2 × 2", () => choisirPartage(4)],
  ];
  return c.map(([titre, agir]) => ({ titre, detail: "commande", agir }));
}

function choixPalette(saisie) {
  const s = saisie.trim();
  const sortie = [];
  SESSIONS.forEach((ses, i) => {
    if (s && correspondTout("onglet " + ses.nom + " " + ses.hote, s)) {
      sortie.push({ titre: ses.nom, detail: "onglet ouvert", agir: () => activerSession(i) });
    }
  });
  for (const { n, dossier } of connexionsAPlat(ETAT.arbre, [], [])) {
    if (s && !correspondTout([n.nom, n.hote, n.utilisateur, n.protocole, dossier].join(" "), s)) continue;
    sortie.push({
      titre: n.nom,
      detail: [n.protocole, n.hote, dossier].filter(Boolean).join(" · "),
      agir: () => ouvrirSession(n, true, false),
    });
  }
  sortie.push(...commandesPalette().filter((c) => !s || correspondTout(c.titre, s)));
  const rapide = lireConnexionRapide(s);
  if (rapide) {
    const entree = {
      titre: `Connexion rapide ${rapide.protocole.toUpperCase()} vers ${rapide.hote}` + (rapide.port ? ":" + rapide.port : ""),
      detail: "sans enregistrer", agir: () => connexionRapide(rapide),
    };
    // « ssh hôte » ou « user@hôte » : c'est ce que l'on veut d'abord.
    if (/^(ssh|telnet|rdp)\b|@/i.test(s)) sortie.unshift(entree);
    else sortie.push(entree);
  }
  return sortie.slice(0, 60);
}

function rendrePalette() {
  const liste = $("#pal-liste");
  liste.innerHTML = "";
  PALETTE.choix.forEach((c, i) => {
    const el = document.createElement("div");
    el.className = "pal-ligne" + (i === PALETTE.rang ? " choisie" : "");
    el.innerHTML = `<span>${echapper(c.titre)}</span><span class="pal-detail">${echapper(c.detail)}</span>`;
    el.addEventListener("click", () => validerPalette(i));
    liste.appendChild(el);
  });
  if (!PALETTE.choix.length) liste.innerHTML = `<div class="pal-ligne pal-detail">Aucun résultat</div>`;
  const choisie = liste.querySelector(".choisie");
  if (choisie) choisie.scrollIntoView({ block: "nearest" });
}

function ouvrirPalette() {
  if (coffreVerrouille() || $("#modal").classList.contains("open")) return;
  fermerMenus();
  const champ = $("#pal-champ");
  champ.value = "";
  PALETTE = { choix: choixPalette(""), rang: 0 };
  $("#palette").classList.add("open");
  rendrePalette();
  champ.focus();
}

function fermerPalette() {
  $("#palette").classList.remove("open");
  $("#pal-liste").innerHTML = "";
}

function validerPalette(i) {
  const c = PALETTE.choix[i];
  fermerPalette();
  if (c) c.agir();
}

/* --- vue partagée --- */

let PARTAGE = "1";     // disposition : "1", "2", "2v", "3" ou "4" (grille)
let VUES = [];         // session de chaque volet, null si le volet est vide

function choisirPartage(cle) {
  PARTAGE = cle;
  VUES = placer(VUES, nombreDeVolets(cle), SESSIONS, SESSIONS[ONGLET_ACTIF], null, true);
  activerSession(Math.max(ONGLET_ACTIF, 0));
}

/* Les dispositions, dessinées dans le même cadre. */
const CHOIX_VUES = [
  ["1", "Une seule session", ""],
  ["2", "Deux sessions côte à côte", "M12 3v14"],
  ["2v", "Deux sessions l'une au-dessus de l'autre", "M2 10h20"],
  ["3", "Trois sessions côte à côte", "M8.7 3v14M15.3 3v14"],
  ["4", "Quatre sessions en grille (2 × 2)", "M12 3v14M2 10h20"],
];

function boutonsVues() {
  const vues = document.createElement("div");
  vues.className = "vues";
  vues.setAttribute("role", "group");
  vues.setAttribute("aria-label", "Affichage des sessions");
  if (SESSIONS.length > 1) vues.appendChild(boutonSessions());
  CHOIX_VUES.forEach(([n, titre, traits]) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "vue-choix" + (PARTAGE === n ? " on" : "");
    b.setAttribute("aria-label", titre);
    b.setAttribute("aria-pressed", String(PARTAGE === n));
    b.innerHTML = '<svg viewBox="0 0 24 20" aria-hidden="true">' +
      '<rect x="2" y="3" width="20" height="14" rx="2"/><path d="' + traits + '"/></svg>';
    // À la souris, le clavier reste à la session.
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", () => choisirPartage(n));
    b.addEventListener("mouseenter", () => montrerBulle(b, titre));
    b.addEventListener("focus", () => montrerBulle(b, titre));
    b.addEventListener("mouseleave", cacherBulle);
    b.addEventListener("blur", cacherBulle);
    vues.appendChild(b);
  });
  return vues;
}

/* Liste des sessions ouvertes, pour les retrouver quand les onglets débordent. */
function boutonSessions() {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "vue-choix liste-sessions";
  b.setAttribute("aria-label", "Sessions ouvertes");
  b.setAttribute("aria-haspopup", "true");
  b.textContent = "▾ " + SESSIONS.length;
  b.addEventListener("mousedown", (e) => e.preventDefault());
  b.addEventListener("mouseenter", () => montrerBulle(b, "Sessions ouvertes"));
  b.addEventListener("mouseleave", cacherBulle);
  b.addEventListener("click", (e) => {
    e.stopPropagation();
    cacherBulle();
    ouvrirSessions(b);
  });
  return b;
}

function ouvrirSessions(ancre) {
  fermerListe();
  const menu = document.createElement("div");
  menu.className = "selmenu";
  SESSIONS.forEach((s, i) => {
    const item = document.createElement("div");
    item.className = "item" + (i === ONGLET_ACTIF ? " on" : "");
    item.textContent = (s.proto || "?") + " · " + s.nom;
    item.addEventListener("click", () => { fermerListe(); activerSession(SESSIONS.indexOf(s)); });
    menu.appendChild(item);
  });
  document.body.appendChild(menu);
  const r = ancre.getBoundingClientRect();
  menu.style.left = Math.max(6, Math.min(r.left, innerWidth - menu.offsetWidth - 8)) + "px";
  menu.style.top = r.bottom + 4 + "px";
  // Un clic ailleurs referme la liste.
  document.addEventListener("click", fermerListe, { once: true });
}

/** Entrée, Espace et Tab sur un de ces boutons ne partent pas vers la session. */
function toucheDeBoutonVue(e) {
  return !!(e.target.closest && e.target.closest(".vues, .volet-vide, .ic-coffre, .ic-sftp, .champ-btn, .bascule-herite")) &&
    (e.key === "Enter" || e.key === " " || e.key === "Tab");
}

/* Infobulle hors de la barre d'onglets, qui couperait ce qui en dépasse. */
function montrerBulle(cible, texte) {
  cacherBulle();
  const bulle = document.createElement("div");
  bulle.id = "bulle";
  bulle.textContent = texte;
  document.body.appendChild(bulle);
  const r = cible.getBoundingClientRect();
  bulle.style.top = (r.bottom + 8) + "px";
  bulle.style.left = Math.max(6, Math.min(r.left + r.width / 2 - bulle.offsetWidth / 2,
    window.innerWidth - bulle.offsetWidth - 6)) + "px";
}

function cacherBulle() {
  const bulle = $("#bulle");
  if (bulle) bulle.remove();
}

/** Répartit les sessions dans les volets et dessine les volets vides. */
function disposerVues(precedente) {
  const zone = $("#session");
  const active = SESSIONS[ONGLET_ACTIF];
  VUES = placer(VUES, nombreDeVolets(PARTAGE), SESSIONS, active, precedente, false);
  const partage = VUES.length > 1 && SESSIONS.length > 0;
  zone.className = "session" + (partage ? " partage p" + PARTAGE : "");
  SESSIONS.forEach((s) => {
    const rang = VUES.indexOf(s);
    s.vue.classList.toggle("active", rang >= 0);
    s.vue.classList.toggle("courante", s === active);
    s.vue.style.order = rang;
    if (!s.vue.dataset.suivie) {
      s.vue.dataset.suivie = "1";
      // Cliquer dans un volet lui donne le clavier.
      s.vue.addEventListener("mousedown", () => {
        const i = SESSIONS.indexOf(s);
        if (i >= 0 && i !== ONGLET_ACTIF) activerSession(i);
      }, true);
    }
  });
  $$(".volet-vide", zone).forEach((el) => el.remove());
  if (partage) VUES.forEach((s, rang) => { if (!s) zone.appendChild(voletVide(rang)); });
}

/** Met une session dans un volet et lui donne le clavier. */
function placerDansVolet(s, rang) {
  VUES = deposer(VUES, s, rang);
  activerSession(SESSIONS.indexOf(s));
}

/* Un volet sans session propose celles qui ne sont pas affichées. */
function voletVide(rang) {
  const volet = document.createElement("div");
  volet.className = "volet-vide";
  volet.style.order = rang;
  volet.dataset.rang = rang;
  const titre = document.createElement("b");
  titre.textContent = "Volet vide";
  volet.appendChild(titre);
  const bouton = (texte, agir) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "btn ghost";
    b.textContent = texte;
    b.addEventListener("click", agir);
    volet.appendChild(b);
  };
  for (const s of SESSIONS) {
    if (!VUES.includes(s)) bouton((s.proto || "?") + " · " + s.nom, () => placerDansVolet(s, rang));
  }
  bouton("Ouvrir une connexion…", ouvrirPalette);
  return volet;
}

/* Onglet glissé vers la zone des sessions. Des événements de pointeur et non le
   glisser-déposer HTML5, que la fenêtre Windows ne transmet pas toujours. */
function viseeDe(x, y) {
  const barre = $("#tabs").getBoundingClientRect();
  if (x >= barre.left && x <= barre.right && y >= barre.top && y <= barre.bottom) {
    const cadres = $$("#tabs .tab").map((t) => t.getBoundingClientRect());
    const rang = rangInsertion(cadres.map((c) => c.left + c.width / 2), x);
    const trait = rang < cadres.length ? cadres[rang].left - 3 : cadres[cadres.length - 1].right + 1;
    return { onglet: rang, cadre: [trait, barre.top + 3, 0, barre.height - 6] };
  }
  const zone = $("#session");
  const r = zone.getBoundingClientRect();
  if (x < r.left || y < r.top || x > r.right || y > r.bottom) return null;
  if (!zone.classList.contains("partage")) {
    const bord = bordVise(x - r.left, y - r.top, r.width, r.height);
    if (!bord) return null;
    const l = bord === "gauche" || bord === "droite" ? r.width / 2 : r.width;
    const h = bord === "haut" || bord === "bas" ? r.height / 2 : r.height;
    return { bord, cadre: [bord === "droite" ? r.right - l : r.left, bord === "bas" ? r.bottom - h : r.top, l, h] };
  }
  for (const el of $$(".view.active, .volet-vide", zone)) {
    const c = el.getBoundingClientRect();
    if (x >= c.left && x <= c.right && y >= c.top && y <= c.bottom) {
      return { rang: Number(el.style.order), cadre: [c.left, c.top, c.width, c.height] };
    }
  }
  return null;
}

function rendreGlissable(onglet, s) {
  onglet.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || e.target.classList.contains("x")) return;
    const depart = [e.clientX, e.clientY];
    let repere = null;
    const bouger = (ev) => {
      if (!repere) {
        if (Math.hypot(ev.clientX - depart[0], ev.clientY - depart[1]) < 6) return;
        repere = document.createElement("div");
        repere.id = "depot";
        document.body.appendChild(repere);
      }
      const v = viseeDe(ev.clientX, ev.clientY);
      repere.style.display = v ? "block" : "none";
      if (v) ["left", "top", "width", "height"].forEach((p, i) => { repere.style[p] = v.cadre[i] + "px"; });
    };
    const finir = (ev) => {
      window.removeEventListener("pointermove", bouger);
      window.removeEventListener("pointerup", finir);
      window.removeEventListener("pointercancel", finir);
      if (!repere) return;          // simple clic sur l'onglet
      repere.remove();
      const v = ev.type === "pointerup" ? viseeDe(ev.clientX, ev.clientY) : null;
      if (!v || !SESSIONS.includes(s)) return;
      if (v.onglet !== undefined) {
        const active = SESSIONS[ONGLET_ACTIF];
        SESSIONS.splice(0, SESSIONS.length, ...deplacer(SESSIONS, s, v.onglet));
        ONGLET_ACTIF = SESSIONS.indexOf(active);
        rendreOnglets();
      } else if (v.bord) {
        const d = diviser(VUES[0] || null, s, v.bord, SESSIONS);
        PARTAGE = d.cle;
        VUES = d.cases;
        activerSession(SESSIONS.indexOf(s));
      } else {
        placerDansVolet(s, v.rang);
      }
    };
    window.addEventListener("pointermove", bouger);
    window.addEventListener("pointerup", finir);
    window.addEventListener("pointercancel", finir);
  });
}

/* --- coffre : mot de passe et chiffrement --- */

async function changerMotDePasse() {
  const r = await demanderFormulaire("Changer le mot de passe du coffre", [
    { nom: "ancien", label: "Mot de passe actuel", type: "password", large: true },
    { nom: "nouveau", label: "Nouveau mot de passe (8 caractères au moins)", type: "password", large: true },
    { nom: "encore", label: "Nouveau mot de passe, à nouveau", type: "password", large: true },
  ], "Changer");
  if (!r) return;
  if (r.nouveau !== r.encore) { toast("Les deux nouveaux mots de passe diffèrent", false); return; }
  try {
    const rep = await apiAppel("POST", "/api/coffre/mot-de-passe", { ancien: r.ancien, nouveau: r.nouveau }, 120000);
    ouvrirInfo("Mot de passe changé", rep.message ||
      "La mémorisation et l'empreinte sont à réactiver à la prochaine ouverture.");
    await chargerEtat();
  } catch (err) { toast("Mot de passe inchangé : " + err.message, false); }
}

async function renforcerCoffre() {
  if (!(await confirmer("Renforcer le chiffrement du coffre",
    "Les autres postes qui partagent ce coffre doivent d'abord passer en version 1.5.3 : " +
    "les versions précédentes ne sauront plus l'ouvrir. Une copie de l'ancien coffre est gardée. Continuer ?"))) return;
  try {
    const rep = await apiAppel("POST", "/api/coffre/renforcer", undefined, 120000);
    toast(rep.message || "Chiffrement renforcé");
    await chargerEtat();
  } catch (err) { toast("Coffre inchangé : " + err.message, false); }
}

/* --- branchements --- */

function initialiserOutils() {
  const champ = $("#pal-champ");
  champ.addEventListener("input", () => {
    PALETTE = { choix: choixPalette(champ.value), rang: 0 };
    rendrePalette();
  });
  champ.addEventListener("keydown", (e) => {
    e.stopPropagation();
    const n = PALETTE.choix.length;
    if (e.key === "Escape") fermerPalette();
    else if (e.key === "Enter") validerPalette(PALETTE.rang);
    else if ((e.key === "ArrowDown" || e.key === "ArrowUp") && n) {
      PALETTE.rang = (PALETTE.rang + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
      rendrePalette();
    } else return;
    e.preventDefault();
  });
  $("#palette").addEventListener("mousedown", (e) => { if (e.target.id === "palette") fermerPalette(); });

  // Avant les sessions : dans un terminal, Ctrl+K appartient au shell et la
  // palette répond à Ctrl+Maj+K.
  window.addEventListener("keydown", (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || e.code !== "KeyK") return;
    const s = sessionCourante();
    const enSession = s && (s.type === "term" || s.type === "rdp") &&
      !e.target.closest("#tree, .col-left, input, textarea, select");
    if (enSession && !e.shiftKey) return;
    if (FICHIERS || coffreVerrouille()) return;
    e.preventDefault();
    e.stopPropagation();
    ouvrirPalette();
  }, true);

  $("#coffre-mdp").addEventListener("click", changerMotDePasse);
  $("#coffre-renforcer").addEventListener("click", renforcerCoffre);
  surveillerVerrou();
}
