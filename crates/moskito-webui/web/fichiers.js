/* ====================== gestionnaire de fichiers ========================= */
/* Ce poste à gauche, le serveur à droite. Les transferts vont de disque à
   disque côté application ; la page n'affiche que l'avancement. */

let FICHIERS = null;   // fenêtre ouverte, ou null
let EDITEUR = null;    // fichier ouvert dans l'éditeur, ou null

const ENCODAGES_EDITEUR = ["UTF-8", "UTF-16LE", "UTF-16BE", "Windows-1252", "ISO-8859-15"];

function tailleLisible(o) {
  if (o < 1024) return o + " o";
  if (o < 1048576) return (o / 1024).toFixed(1) + " Ko";
  if (o < 1073741824) return (o / 1048576).toFixed(1) + " Mo";
  return (o / 1073741824).toFixed(2) + " Go";
}

function droitsLisibles(mode) {
  if (mode === null || mode === undefined) return "";
  return (mode & 0o777).toString(8).padStart(3, "0");
}

/** SFTP en SSH, partage de fichiers Windows en RDP. */
function aDesFichiers(n) {
  return !!n && !n.dossier && /^(SSH|RDP)/i.test(n.protocole || "");
}

async function ouvrirSftp(n) {
  fermerMenus();
  if (!aDesFichiers(n)) {
    toast("Les fichiers demandent une connexion SSH ou RDP", false);
    return;
  }
  if (MODE_DEMO) { toast("Indisponible en démonstration", false); return; }
  if (FICHIERS) await fermerFichiers();
  // Fermeture refusée (transfert, fichier modifié) : on ne change pas de machine.
  if (FICHIERS) return;
  const f = {
    noeud: n.id, id: null, transferts: 0, windows: /^RDP/i.test(n.protocole || ""),
    local: { cote: "local", chemin: "", entrees: [], choix: new Set(), dernier: -1, parent: null, sep: "/" },
    distant: { cote: "distant", chemin: "", entrees: [], choix: new Set(), dernier: -1 },
    actif: "distant",
  };
  FICHIERS = f;
  // La machine visée reste écrite sous les yeux : on y envoie et on y supprime.
  const proto = (n.protocole || "").toUpperCase().startsWith("RDP") ? "RDP" : "SSH";
  $("#fic-titre").textContent = `Fichiers — ${n.nom} · ${proto}${n.hote ? " (" + n.hote + ")" : ""}`;
  volet("distant").querySelector(".fic-tete b").textContent = `${proto} · ${n.nom}`;
  for (const cote of ["local", "distant"]) {
    volet(cote).querySelector(".fic-liste").innerHTML = "";
    volet(cote).querySelector(".fic-chemin").value = "";
  }
  $("#fichiers").classList.add("open");
  volet("distant").querySelector('[data-fic="droits"]').title =
    f.windows ? "Les droits ne se règlent pas sur un partage Windows" : "";
  majBoutons();
  etatFichiers("Connexion au serveur…");
  try {
    const rep = await apiAppel("POST", "/api/sftp/ouvrir", { id_noeud: n.id }, 120000);
    if (FICHIERS !== f) {
      apiAppel("DELETE", "/api/sftp/" + rep.id).catch(() => {});
      return;
    }
    f.id = rep.id;
    await Promise.all([lister("local", rep.local), lister("distant", rep.chemin)]);
  } catch (err) {
    if (FICHIERS !== f) return;
    etatFichiers(err.message, true);
    const q = err.reponse && err.reponse.cle_ssh;
    if (q && (await accepterCleSsh(q)) && FICHIERS === f) await ouvrirSftp(trouverNoeud(n.id) || n);
  }
}

async function fermerFichiers() {
  const f = FICHIERS;
  if (!f) return;
  if (EDITEUR && !(await fermerEditeur())) return;
  if (f.transferts > 0 &&
      !(await confirmer("Transfert en cours", "Fermer la fenêtre arrête le transfert. Continuer ?"))) return;
  FICHIERS = null;
  $("#fichiers").classList.remove("open");
  if (f.id) apiAppel("DELETE", "/api/sftp/" + f.id).catch(() => {});
}

function volet(cote) { return $(cote === "local" ? "#fic-local" : "#fic-distant"); }

function etatFichiers(texte, erreur) {
  const e = $("#fic-etat");
  e.textContent = texte;
  e.classList.toggle("erreur", !!erreur);
}

function joindreChemin(cote, dossier, nom) {
  const sep = cote === "local" ? FICHIERS.local.sep : "/";
  return dossier.endsWith(sep) ? dossier + nom : dossier + sep + nom;
}

function actionFichiers(cote, corps) {
  if (cote === "local") return apiAppel("POST", "/api/local", corps, 120000);
  return apiAppel("POST", "/api/sftp", { id: FICHIERS.id, ...corps }, 600000);
}

async function lister(cote, chemin) {
  const f = FICHIERS;
  if (!f || !f.id) return false;
  const v = f[cote];
  const liste = volet(cote).querySelector(".fic-liste");
  liste.classList.add("charge");
  try {
    const rep = await actionFichiers(cote, { action: "lister", chemin: chemin });
    if (FICHIERS !== f) return false;
    const garde = rep.chemin === v.chemin ? v.choix : new Set();
    v.chemin = rep.chemin;
    v.entrees = rep.entrees;
    v.choix = new Set([...garde].filter((n) => rep.entrees.some((e) => e.nom === n)));
    v.dernier = -1;
    if (cote === "local") { v.parent = rep.parent; v.sep = rep.separateur; v.affiche = rep.affiche; }
    afficherVolet(cote);
    etatFichiers("");
    return true;
  } catch (err) {
    if (FICHIERS === f) {
      etatFichiers(err.message, true);
      volet(cote).querySelector(".fic-chemin").value = v.affiche || v.chemin;
    }
    return false;
  } finally {
    liste.classList.remove("charge");
    majBoutons();
  }
}

/** Grise ce qui ne s'applique pas à l'état présent des deux volets. */
function majBoutons() {
  const f = FICHIERS;
  if (!f) return;
  for (const cote of ["local", "distant"]) {
    const v = f[cote];
    const partages = cote === "distant" && f.windows && v.chemin === "/";
    const actifs = boutonsFichiers({
      cote, choix: v.choix.size, connecte: !!f.id && v.chemin !== "",
      parent: cote === "local" ? !!v.parent : v.chemin !== "/",
      partages, droits: !f.windows, transfert: f.transferts > 0,
    });
    volet(cote).querySelectorAll("[data-fic]").forEach((b) => b.classList.toggle("off", !actifs[b.dataset.fic]));
    $(cote === "local" ? "#fic-vers-distant" : "#fic-vers-local").classList.toggle("off",
      !actifs.copier || (cote === "distant" ? f.local.chemin === "" : f.distant.chemin === "" || (f.windows && f.distant.chemin === "/")));
  }
}

function afficherVolet(cote) {
  const v = FICHIERS[cote];
  const bloc = volet(cote);
  bloc.querySelector(".fic-chemin").value = v.affiche || v.chemin;
  const liste = bloc.querySelector(".fic-liste");
  const defilement = liste.scrollTop;
  liste.innerHTML = "";
  v.entrees.forEach((e, rang) => {
    const ligne = document.createElement("div");
    ligne.className = "fic-ligne" + (v.choix.has(e.nom) ? " choisie" : "");
    ligne.draggable = true;
    ligne.innerHTML =
      `<span class="fic-nom">${e.dossier ? "📁" : "📄"} ${echapper(e.nom)}${e.lien ? " ↗" : ""}</span>` +
      `<span class="fic-taille">${e.dossier ? "" : tailleLisible(e.taille)}</span>` +
      `<span class="fic-date">${e.modifie ? dateCourte(e.modifie * 1000) : ""}</span>` +
      `<span class="fic-droits">${droitsLisibles(e.droits)}</span>`;
    ligne.title = e.nom;
    ligne.addEventListener("click", (ev) => choisir(cote, rang, ev));
    ligne.addEventListener("dblclick", () => ouvrirEntree(cote, e));
    ligne.addEventListener("dragstart", (ev) => {
      if (!v.choix.has(e.nom)) { v.choix = new Set([e.nom]); marquerChoix(cote); }
      ev.dataTransfer.setData("application/x-moskito-fichiers", cote);
      ev.dataTransfer.effectAllowed = "copy";
    });
    liste.appendChild(ligne);
  });
  liste.scrollTop = defilement;
}

function marquerChoix(cote) {
  const v = FICHIERS[cote];
  $$(".fic-ligne", volet(cote)).forEach((l, i) =>
    l.classList.toggle("choisie", v.choix.has(v.entrees[i].nom)));
  majBoutons();
}

function choisir(cote, rang, ev) {
  const v = FICHIERS[cote];
  const nom = v.entrees[rang].nom;
  FICHIERS.actif = cote;
  if (ev.shiftKey && v.dernier >= 0) {
    const [a, b] = [v.dernier, rang].sort((x, y) => x - y);
    if (!ev.ctrlKey) v.choix.clear();
    for (let i = a; i <= b; i++) v.choix.add(v.entrees[i].nom);
  } else if (ev.ctrlKey || ev.metaKey) {
    if (!v.choix.delete(nom)) v.choix.add(nom);
    v.dernier = rang;
  } else {
    v.choix = new Set([nom]);
    v.dernier = rang;
  }
  marquerChoix(cote);
}

function ouvrirEntree(cote, e) {
  const chemin = joindreChemin(cote, FICHIERS[cote].chemin, e.nom);
  return e.dossier ? lister(cote, chemin) : ouvrirEditeur(cote, chemin, e.nom);
}

function dossierParent(cote) {
  const v = FICHIERS[cote];
  if (cote === "local") return v.parent ? lister(cote, v.parent) : null;
  if (v.chemin && v.chemin !== "/") return lister(cote, v.chemin.replace(/\/[^/]*\/?$/, "") || "/");
}

/** Éléments choisis d'un volet, avec leur chemin complet. */
function selection(cote) {
  const v = FICHIERS[cote];
  return v.entrees.filter((e) => v.choix.has(e.nom))
    .map((e) => ({ ...e, chemin: joindreChemin(cote, v.chemin, e.nom) }));
}

async function creerElement(cote, action) {
  const dossier = action === "creer_dossier";
  const nom = await demander(dossier ? "Nouveau dossier" : "Nouveau fichier",
    dossier ? "Nom du dossier à créer :" : "Nom du fichier à créer :", "");
  if (!nom || !FICHIERS) return;
  if (/[/\\]/.test(nom)) { toast("Un nom ne contient pas de barre oblique", false); return; }
  try {
    await actionFichiers(cote, { action: action, chemin: joindreChemin(cote, FICHIERS[cote].chemin, nom) });
    await lister(cote, FICHIERS[cote].chemin);
  } catch (err) { etatFichiers(err.message, true); }
}

async function renommerElement(cote) {
  const [e] = selection(cote);
  if (!e) { toast("Choisissez un élément à renommer", false); return; }
  const nom = await demander("Renommer", "Nouveau nom (ou chemin complet pour déplacer) :", e.nom);
  if (!nom || nom === e.nom || !FICHIERS) return;
  const complet = /^([/\\]|~|[A-Za-z]:)/.test(nom);
  try {
    await actionFichiers(cote, {
      action: "renommer", chemin: e.chemin,
      vers: complet ? nom : joindreChemin(cote, FICHIERS[cote].chemin, nom),
    });
    await lister(cote, FICHIERS[cote].chemin);
  } catch (err) { etatFichiers(err.message, true); }
}

async function supprimerElements(cote) {
  const choisis = selection(cote);
  if (!choisis.length) { toast("Choisissez les éléments à supprimer", false); return; }
  const quoi = choisis.length === 1 ? `« ${choisis[0].nom} »` : choisis.length + " éléments";
  const ok = await confirmer("Supprimer", cote === "local"
    ? `Mettre ${quoi} à la corbeille de ce poste ?`
    : `Supprimer définitivement ${quoi} du serveur, contenu des dossiers compris ?`);
  if (!ok || !FICHIERS) return;
  try {
    for (const e of choisis) {
      etatFichiers("Suppression de " + e.nom + "…");
      await actionFichiers(cote, { action: "supprimer", chemin: e.chemin });
    }
    etatFichiers("");
  } catch (err) { toast("Suppression interrompue : " + err.message, false); }
  if (FICHIERS) await lister(cote, FICHIERS[cote].chemin);
}

async function changerDroits() {
  const choisis = selection("distant");
  if (!choisis.length) { toast("Choisissez des éléments du serveur", false); return; }
  if (choisis[0].droits === null) { toast("Les droits ne se règlent pas sur un partage Windows", false); return; }
  const champs = [{ nom: "droits", label: "Droits (octal, ex. 644)", valeur: droitsLisibles(choisis[0].droits), large: true }];
  if (choisis.some((e) => e.dossier)) {
    champs.push({ nom: "portee", label: "Dossiers", type: "select", valeur: "Le dossier seul",
      options: ["Le dossier seul", "Avec tout son contenu"], large: true });
  }
  const r = await demanderFormulaire("Droits", champs, "Appliquer");
  if (!r || !FICHIERS) return;
  if (!/^[0-7]{3,4}$/.test(r.droits)) { toast("Droits invalides : trois ou quatre chiffres de 0 à 7", false); return; }
  try {
    for (const e of choisis) {
      await actionFichiers("distant", {
        action: "droits", chemin: e.chemin, droits: parseInt(r.droits, 8),
        recursif: r.portee === "Avec tout son contenu",
      });
    }
  } catch (err) { toast("Droits non appliqués : " + err.message, false); }
  if (FICHIERS) await lister("distant", FICHIERS.distant.chemin);
}

/** Copie la sélection d'un volet vers le dossier affiché par l'autre. */
async function transferer(depuis) {
  if (FICHIERS && FICHIERS.transferts > 0) { toast("Un transfert est déjà en cours", false); return; }
  const f = FICHIERS;
  if (!f || !f.id) return;
  if (f.transferts > 0) { toast("Un transfert est déjà en cours", false); return; }
  const vers = depuis === "local" ? "distant" : "local";
  const choisis = selection(depuis);
  if (!choisis.length) { toast("Choisissez ce qu'il faut copier", false); return; }
  const presents = new Set(f[vers].entrees.map((e) => e.nom));
  const communs = choisis.filter((e) => presents.has(e.nom));
  let remplacer = false;
  if (communs.length) {
    const r = await demanderFormulaire("Déjà présent à l'arrivée", [{
      nom: "choix", type: "select", large: true,
      label: communs.length === 1 ? `« ${communs[0].nom} » existe déjà` : communs.length + " éléments existent déjà",
      valeur: "Garder les fichiers présents",
      options: ["Garder les fichiers présents", "Remplacer les fichiers présents"],
    }], "Copier");
    if (!r) return;
    remplacer = r.choix === "Remplacer les fichiers présents";
  }
  if (FICHIERS !== f) return;
  let id;
  try {
    id = (await apiAppel("POST", "/api/sftp/transfert", {
      id: f.id, sens: depuis === "local" ? "envoi" : "reception",
      sources: choisis.map((e) => e.chemin), destination: f[vers].chemin, remplacer: remplacer,
    })).transfert;
  } catch (err) { etatFichiers(err.message, true); return; }
  await suivreTransfert(f, id, vers);
}

/** Barre de progression au pied de la fenêtre ; `part` null : taille inconnue. */
function montrerProgression(texte, part) {
  etatFichiers(texte);
  const jauge = $("#fic-jauge");
  jauge.hidden = false;
  jauge.classList.toggle("attente", part === null);
  jauge.firstElementChild.style.width = part === null ? "" : part + "%";
  $(".fic-pied").classList.add("actif");
}

function finProgression() {
  $("#fic-jauge").hidden = true;
  $(".fic-pied").classList.remove("actif");
}

async function suivreTransfert(f, id, vers) {
  f.transferts++;
  majBoutons();
  const arret = $("#fic-arreter");
  arret.style.display = "";
  arret.onclick = () => apiAppel("DELETE", "/api/sftp/transfert/" + id).catch(() => {});
  const sens = vers === "distant" ? "Envoi" : "Réception";
  const depart = Date.now();
  montrerProgression("Préparation…", null);
  let bilan = null, panne = null;
  try {
    while (FICHIERS === f) {
      const a = await apiAppel("GET", "/api/sftp/transfert/" + id);
      if (a.fini) { bilan = a.bilan; break; }
      if (a.courant) {
        const s = suiviTransfert(sens, a.courant, a.octets, a.total, (Date.now() - depart) / 1000, tailleLisible);
        montrerProgression(s.texte, s.part);
      }
      await new Promise((ok) => setTimeout(ok, 300));
    }
  } catch (err) { panne = err.message; }
  f.transferts--;
  arret.style.display = "none";
  if (FICHIERS !== f) return;
  finProgression();
  await lister(vers, f[vers].chemin);
  if (bilan) annoncerBilan(bilan, sens);
  else { etatFichiers("✗ Échec : " + panne, true); toast("Échec : " + panne, false); }
}

function annoncerBilan(b, sens) {
  const texte = [`${b.fichiers} fichier(s) copié(s)`];
  if (b.ignores) texte.push(`${b.ignores} déjà présent(s), gardé(s)`);
  const rate = b.echecs.length > 0;
  const fin = rate ? "✗ " + sens + " : échec" : b.arrete ? "■ " + sens + " arrêté" : "✓ " + sens + " : terminé";
  etatFichiers(fin + " — " + texte.join(", "), rate);
  toast(sens + (rate ? " : échec" : b.arrete ? " arrêté" : " : terminé"), !rate);
  if (rate) {
    ouvrirInfo("Certains éléments n'ont pas été copiés", b.echecs.slice(0, 12).join("\n") +
      (b.echecs.length > 12 ? `\n… et ${b.echecs.length - 12} autres` : ""));
  }
}

/* --- glisser depuis le gestionnaire de fichiers du système --- */

/** Fichiers et dossiers lâchés, avec leur chemin relatif. */
async function contenuLache(dataTransfer) {
  const racines = [...dataTransfer.items]
    .map((i) => (i.webkitGetAsEntry ? i.webkitGetAsEntry() : null)).filter(Boolean);
  if (!racines.length) return [...dataTransfer.files].map((f) => ({ chemin: f.name, fichier: f }));
  const sortie = [];
  async function parcourir(entree, prefixe) {
    const chemin = prefixe + entree.name;
    if (entree.isFile) {
      sortie.push({ chemin, fichier: await new Promise((ok, non) => entree.file(ok, non)) });
      return;
    }
    sortie.push({ chemin, fichier: null });
    const lecteur = entree.createReader();
    for (;;) {
      const lot = await new Promise((ok, non) => lecteur.readEntries(ok, non));
      if (!lot.length) break;
      for (const e of lot) await parcourir(e, chemin + "/");
    }
  }
  for (const r of racines) await parcourir(r, "");
  return sortie;
}

/** Envoie un fichier au serveur local en disant où il en est (`fetch` ne le dit pas). */
function deposerFichier(url, fichier, signal, avancer) {
  return new Promise((ok, non) => {
    const x = new XMLHttpRequest();
    x.open("POST", url);
    if (JETON) x.setRequestHeader("X-Moskito-Token", JETON);
    x.upload.onprogress = (ev) => avancer(ev.loaded);
    x.onload = () => {
      if (x.status < 200 || x.status >= 300) return non(new Error("HTTP " + x.status));
      try { ok(JSON.parse(x.responseText)); } catch (err) { non(err); }
    };
    x.onerror = () => non(new Error("envoi interrompu"));
    x.onabort = () => non(new Error("arrêté"));
    signal.addEventListener("abort", () => x.abort());
    x.send(fichier);
  });
}

async function envoyerLaches(elements) {
  const f = FICHIERS;
  if (!f || !f.id || !elements.length) return;
  if (f.transferts > 0) { toast("Un transfert est déjà en cours", false); return; }
  const destination = f.distant.chemin;
  const presents = new Set(f.distant.entrees.map((e) => e.nom));
  let remplacer = false;
  if (elements.some((e) => presents.has(e.chemin.split("/")[0]))) {
    remplacer = await confirmer("Déjà présent sur le serveur",
      "Des éléments du même nom existent déjà. Remplacer les fichiers présents ? (Non : ils sont gardés.)");
  }
  const bilan = { fichiers: 0, ignores: 0, echecs: [], arrete: false };
  const arret = $("#fic-arreter");
  const controle = new AbortController();
  arret.style.display = "";
  arret.onclick = () => { bilan.arrete = true; controle.abort(); };
  f.transferts++;
  majBoutons();
  const total = elements.reduce((n, e) => n + (e.fichier ? e.fichier.size : 0), 0);
  const depart = Date.now();
  let faits = 0;
  montrerProgression("Préparation…", null);
  for (const e of elements) {
    if (bilan.arrete || FICHIERS !== f) break;
    const morceaux = e.chemin.split("/");
    const nom = morceaux.pop();
    const dossier = morceaux.reduce((d, m) => joindreChemin("distant", d, m), destination);
    try {
      if (!e.fichier) {
        // Un dossier déjà là n'est pas une erreur.
        await actionFichiers("distant", { action: "creer_dossier", chemin: joindreChemin("distant", dossier, nom) })
          .catch(() => {});
        continue;
      }
      const url = "/api/sftp/envoyer?id=" + encodeURIComponent(f.id) +
        "&dossier=" + encodeURIComponent(dossier) + "&nom=" + encodeURIComponent(nom) +
        "&remplacer=" + remplacer;
      const avancer = (octets) => {
        const p = suiviTransfert("Envoi", e.chemin, faits + octets, total, (Date.now() - depart) / 1000, tailleLisible);
        montrerProgression(p.texte, p.part);
      };
      avancer(0);
      const rep = await deposerFichier(url, e.fichier, controle.signal, avancer);
      faits += e.fichier.size;
      if (rep.ok) bilan.fichiers++;
      else if (/existe déjà/.test(rep.message || "")) bilan.ignores++;
      else bilan.echecs.push(e.chemin + " : " + rep.message);
    } catch (err) {
      if (!bilan.arrete) bilan.echecs.push(e.chemin + " : " + err.message);
    }
  }
  f.transferts--;
  arret.style.display = "none";
  if (FICHIERS !== f) return;
  finProgression();
  await lister("distant", f.distant.chemin);
  annoncerBilan(bilan, "Envoi");
}

/* --- éditeur et aperçu --- */

async function ouvrirEditeur(cote, chemin, nom, encodage) {
  const f = FICHIERS;
  if (!f) return;
  etatFichiers("Ouverture de " + nom + "…");
  let rep;
  try {
    rep = await apiAppel("POST", "/api/fichier/lire",
      { id: f.id, cote: cote, chemin: chemin, encodage: encodage || null }, 120000);
  } catch (err) { etatFichiers(err.message, true); return; }
  if (FICHIERS !== f) return;
  etatFichiers("");
  const image = !!rep.image;
  EDITEUR = { cote, chemin, nom, image, ...rep, origine: rep.texte };
  $("#edi-titre").textContent = nom + (cote === "local" ? " (ce poste)" : " (serveur)");
  $("#edi-texte").style.display = image ? "none" : "";
  $("#edi-image").style.display = image ? "" : "none";
  $("#edi-enregistrer").style.display = image ? "none" : "";
  $("#edi-encodage").style.display = image ? "none" : "";
  if (image) $("#edi-image img").src = rep.image;
  else {
    $("#edi-texte").value = rep.texte;
    $("#edi-encodage").value = rep.encodage;
    $("#edi-infos").textContent = (rep.crlf ? "Fins de ligne Windows" : "Fins de ligne Unix") + (rep.bom ? " · avec BOM" : "");
  }
  if (image) $("#edi-infos").textContent = "Aperçu";
  $("#editeur").classList.add("open");
  if (!image) { $("#edi-texte").focus(); $("#edi-texte").setSelectionRange(0, 0); }
}

function editeurModifie() {
  return !!EDITEUR && !EDITEUR.image && $("#edi-texte").value !== EDITEUR.origine;
}

/** Ferme l'éditeur ; faux si l'utilisateur préfère y rester. */
async function fermerEditeur() {
  if (editeurModifie() &&
      !(await confirmer("Modifications non enregistrées", "Fermer sans enregistrer « " + EDITEUR.nom + " » ?"))) return false;
  EDITEUR = null;
  $("#editeur").classList.remove("open");
  $("#edi-image img").removeAttribute("src");
  $("#edi-texte").value = "";
  return true;
}

async function enregistrerEditeur(forcer) {
  const e = EDITEUR;
  if (!e || e.image || !FICHIERS) return;
  const texte = $("#edi-texte").value;
  let rep;
  try {
    rep = await apiAppel("POST", "/api/fichier/ecrire", {
      id: FICHIERS.id, cote: e.cote, chemin: e.chemin, texte: texte, encodage: $("#edi-encodage").value,
      bom: e.bom, crlf: e.crlf, taille: e.taille, modifie: e.modifie, forcer: !!forcer,
    }, 600000);
  } catch (err) { toast("Enregistrement impossible : " + err.message, false); return; }
  if (EDITEUR !== e) return;
  if (rep.conflit) {
    if (await confirmer("Fichier modifié entre-temps",
      "« " + e.nom + " » a changé depuis son ouverture. L'écraser avec votre version ?")) await enregistrerEditeur(true);
    return;
  }
  e.taille = rep.taille;
  e.modifie = rep.modifie;
  e.origine = texte;
  toast("Enregistré : " + e.nom);
  await lister(e.cote, FICHIERS[e.cote].chemin);
}

/* --- branchements --- */

/** Le bouton reste enfoncé tant que son action dure, assez longtemps pour se voir. */
async function pendant(bouton, action) {
  if (bouton.classList.contains("occupe") || bouton.classList.contains("off")) return;
  bouton.classList.add("occupe");
  const vu = new Promise((ok) => setTimeout(ok, 250));
  try { await action(); } finally {
    await vu;
    bouton.classList.remove("occupe");
  }
}

function actionBouton(cote, quoi) {
  if (quoi === "parent") return dossierParent(cote);
  if (quoi === "actualiser") return lister(cote, FICHIERS[cote].chemin);
  if (quoi === "dossier") return creerElement(cote, "creer_dossier");
  if (quoi === "fichier") return creerElement(cote, "creer_fichier");
  if (quoi === "renommer") return renommerElement(cote);
  if (quoi === "supprimer") return supprimerElements(cote);
  if (quoi === "droits") return changerDroits();
  const [e] = selection(cote);
  if (e) return ouvrirEntree(cote, e);
  toast("Choisissez un fichier", false);
}

function initialiserFichiers() {
  $("#fic-fermer").addEventListener("click", fermerFichiers);
  $("#fic-vers-distant").addEventListener("click", (ev) => pendant(ev.currentTarget, () => transferer("local")));
  $("#fic-vers-local").addEventListener("click", (ev) => pendant(ev.currentTarget, () => transferer("distant")));
  for (const cote of ["local", "distant"]) {
    const bloc = volet(cote);
    bloc.addEventListener("mousedown", () => { if (FICHIERS) FICHIERS.actif = cote; });
    bloc.querySelectorAll("[data-fic]").forEach((b) => b.addEventListener("click", () => {
      if (!FICHIERS || !FICHIERS.id) return;
      pendant(b, () => actionBouton(cote, b.dataset.fic));
    }));
    bloc.querySelector(".fic-chemin").addEventListener("keydown", (ev) => {
      ev.stopPropagation();
      if (ev.key !== "Enter" || !FICHIERS) return;
      ev.preventDefault();
      lister(cote, ev.target.value.trim());
      ev.target.blur();
    });
  }
  // Lâcher sur un volet : depuis l'autre volet, ou depuis le système.
  for (const cote of ["local", "distant"]) {
    const liste = volet(cote).querySelector(".fic-liste");
    const accepte = (ev) => {
      const types = ev.dataTransfer.types;
      return types.includes("application/x-moskito-fichiers") || (cote === "distant" && types.includes("Files"));
    };
    liste.addEventListener("dragover", (ev) => {
      if (!accepte(ev)) return;
      ev.preventDefault();
      liste.classList.add("cible");
    });
    liste.addEventListener("dragleave", () => liste.classList.remove("cible"));
    liste.addEventListener("drop", (ev) => {
      liste.classList.remove("cible");
      if (!accepte(ev)) return;
      ev.preventDefault();
      const depuis = ev.dataTransfer.getData("application/x-moskito-fichiers");
      if (depuis) { if (depuis !== cote) transferer(depuis); return; }
      contenuLache(ev.dataTransfer).then(envoyerLaches)
        .catch((err) => etatFichiers("Lecture impossible : " + err.message, true));
    });
  }
  // Un fichier lâché à côté ne doit pas remplacer la page.
  for (const type of ["dragover", "drop"]) {
    window.addEventListener(type, (ev) => {
      if (ev.dataTransfer && ev.dataTransfer.types.includes("Files")) ev.preventDefault();
    });
  }

  const choix = $("#edi-encodage");
  choix.innerHTML = ENCODAGES_EDITEUR.map((e) => `<option>${e}</option>`).join("");
  choix.addEventListener("change", async () => {
    const e = EDITEUR;
    if (!e) return;
    if (editeurModifie() && !(await confirmer("Relire le fichier",
      "Relire en " + choix.value + " abandonne vos modifications. Continuer ?"))) { choix.value = e.encodage; return; }
    await ouvrirEditeur(e.cote, e.chemin, e.nom, choix.value);
    if (EDITEUR === e) choix.value = e.encodage;
  });
  $("#edi-enregistrer").addEventListener("click", () => enregistrerEditeur(false));
  $("#edi-fermer").addEventListener("click", fermerEditeur);

  // Les touches de la fenêtre de fichiers ne vont jamais à la session derrière.
  window.addEventListener("keydown", (ev) => {
    if (!FICHIERS || $("#verrou").classList.contains("open") || $("#modal").classList.contains("open")) return;
    // Sauf dans les champs de chemin : arrêtée ici, Entrée ne les atteindrait pas.
    if (!ev.target.closest(".fic-chemin")) ev.stopPropagation();
    if (EDITEUR) {
      if (ev.key === "Escape") { ev.preventDefault(); fermerEditeur(); }
      else if ((ev.ctrlKey || ev.metaKey) && ev.code === "KeyS") { ev.preventDefault(); enregistrerEditeur(false); }
      return;
    }
    if (ev.target.closest("input, textarea, select")) return;
    const cote = FICHIERS.actif;
    if (ev.key === "Escape") fermerFichiers();
    else if (!FICHIERS.id) return;
    else if (ev.key === "Backspace") dossierParent(cote);
    else if (ev.key === "Delete") supprimerElements(cote);
    else if (ev.key === "F2") renommerElement(cote);
    else if (ev.key === "F5") lister(cote, FICHIERS[cote].chemin);
    else if ((ev.ctrlKey || ev.metaKey) && ev.code === "KeyA") {
      FICHIERS[cote].choix = new Set(FICHIERS[cote].entrees.map((e) => e.nom));
      marquerChoix(cote);
    } else return;
    ev.preventDefault();
  }, true);
}
