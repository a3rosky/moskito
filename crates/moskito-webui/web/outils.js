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
    ["Fichiers (SFTP) de la connexion sélectionnée", () => ouvrirSftp(SELECTION)],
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

let PARTAGE = 1;       // nombre de vues : 1, 2, 3 ou 4 (grille)
let VUES = [];         // sessions affichées, dans l'ordre des cases

function choisirPartage(n) {
  PARTAGE = n;
  VUES = [];
  activerSession(Math.max(ONGLET_ACTIF, 0));
}

/* Les quatre dispositions, dessinées dans le même cadre. */
const CHOIX_VUES = [
  [1, "Une seule session", ""],
  [2, "Deux sessions côte à côte", "M12 3v14"],
  [3, "Trois sessions côte à côte", "M8.7 3v14M15.3 3v14"],
  [4, "Quatre sessions en grille (2 × 2)", "M12 3v14M2 10h20"],
];

function boutonsVues() {
  const vues = document.createElement("div");
  vues.className = "vues";
  vues.setAttribute("role", "group");
  vues.setAttribute("aria-label", "Affichage des sessions");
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

/** Entrée, Espace et Tab sur un de ces boutons ne partent pas vers la session. */
function toucheDeBoutonVue(e) {
  return !!(e.target.closest && e.target.closest(".vues, .ic-coffre, .ic-sftp, .champ-btn, .bascule-herite")) &&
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

/** Répartit les sessions dans les cases ; la session active en occupe une. */
function disposerVues(precedente) {
  const zone = $("#session");
  const active = SESSIONS[ONGLET_ACTIF];
  const cases = Math.min(PARTAGE, SESSIONS.length);
  VUES = VUES.filter((s) => SESSIONS.includes(s)).slice(0, cases);
  if (active && !VUES.includes(active)) {
    const rang = VUES.indexOf(precedente);
    if (VUES.length < cases) VUES.push(active);
    else VUES[rang >= 0 ? rang : 0] = active;
  }
  for (const s of SESSIONS) {
    if (VUES.length >= cases) break;
    if (!VUES.includes(s)) VUES.push(s);
  }
  // Les cases suivent l'ordre des onglets.
  VUES.sort((a, b) => SESSIONS.indexOf(a) - SESSIONS.indexOf(b));
  zone.className = "session" + (cases > 1 ? " partage p" + PARTAGE : "");
  SESSIONS.forEach((s) => {
    const rang = VUES.indexOf(s);
    s.vue.classList.toggle("active", rang >= 0);
    s.vue.classList.toggle("courante", s === active);
    s.vue.style.order = rang;
    if (!s.vue.dataset.suivie) {
      s.vue.dataset.suivie = "1";
      // Cliquer dans une case lui donne le clavier.
      s.vue.addEventListener("mousedown", () => {
        const i = SESSIONS.indexOf(s);
        if (i >= 0 && i !== ONGLET_ACTIF) activerSession(i);
      }, true);
    }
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
