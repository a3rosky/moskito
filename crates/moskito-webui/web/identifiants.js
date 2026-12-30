/* ======================== identifiants du coffre ========================= */
/* La liste ne contient jamais les mots de passe : la page n'en demande un
   qu'au clic sur « Afficher » ou « Copier ». */

let IDENTIFIANTS = [];
let IDENT_CHOISI = null;     // nom de la fiche affichée ; "" : création

async function chargerIdentifiants() {
  if (MODE_DEMO) return;
  const rep = await apiAppel("GET", "/api/identifiants");
  IDENTIFIANTS = rep.identifiants || [];
}

function ficheIdentifiant(nom) {
  const voulu = String(nom || "").toLowerCase();
  return IDENTIFIANTS.find((f) => f.nom.toLowerCase() === voulu) || null;
}

function compteIdentifiant(f) {
  if (!f.utilisateur) return "sans utilisateur";
  return (f.domaine ? f.domaine + "\\" : "") + f.utilisateur;
}

/** Choix « valeur / libellé » pour les formulaires et le panneau. */
function choixIdentifiants(sans) {
  return [{ valeur: "", libelle: sans || "Saisie manuelle" }].concat(
    IDENTIFIANTS.map((f) => ({ valeur: f.nom, libelle: f.nom === compteIdentifiant(f) ? f.nom : f.nom + " — " + compteIdentifiant(f) })));
}

/* --- panneau des propriétés --- */

/* État du bouton « Héritage » du panneau, appliqué à l'enregistrement. */
let HERITE = false;

function remplirChoixIdentifiant(n) {
  const liste = $("#f-ident");
  const choix = choixIdentifiants("Saisie manuelle");
  if (n.identifiant && !ficheIdentifiant(n.identifiant)) {
    choix.push({ valeur: n.identifiant, libelle: n.identifiant + " (introuvable)" });
  }
  liste.innerHTML = choix.map((c) =>
    `<option value="${echapper(c.valeur)}">${echapper(c.libelle)}</option>`).join("");
  const fiche = ficheIdentifiant(n.identifiant);
  liste.value = fiche ? fiche.nom : n.identifiant || "";
  HERITE = !!n.herite;
  majChampsIdentifiant(n);
}

/** Le bouton dit d'un coup d'œil si les identifiants viennent du dossier. */
function majBoutonHerite(n) {
  const parent = n === ETAT.arbre ? null : trouverParent(n.id);
  // À la racine, il n'y a aucun dossier dont hériter.
  $("#champ-herite").style.display = parent && (parent !== ETAT.arbre || n.recu) ? "" : "none";
  if (!parent) return;
  const dossier = "« " + (n.recu ? n.recu.dossier : parent.nom) + " »";
  const b = $("#f-herite");
  b.textContent = HERITE ? "✓ Hérite du dossier " + dossier : "Hériter du dossier " + dossier;
  b.title = b.textContent;
  b.classList.toggle("on", HERITE);
  b.setAttribute("aria-pressed", String(HERITE));
}

/** Les champs montrent ceux de la connexion, modifiables ; ceux du dossier
    quand elle en hérite ; un autre identifiant choisi, en aperçu. */
function majChampsIdentifiant(n) {
  majBoutonHerite(n);
  const liste = $("#f-ident"), user = $("#f-user"), pass = $("#f-pass"), domaine = $("#f-domain");
  const actuel = String(n.identifiant || "").toLowerCase();
  const nom = liste.value;
  const fiche = ficheIdentifiant(nom);
  const nouveau = !HERITE && !!nom && nom.toLowerCase() !== actuel;
  // Revenir à la saisie manuelle vide les champs de l'identifiant quitté.
  const detache = !HERITE && !nom && !!actuel;
  liste.disabled = HERITE;
  for (const champ of [user, pass, domaine]) champ.disabled = HERITE || nouveau;
  const recu = n.recu || {};
  if (HERITE) {
    user.value = n.utilisateur || recu.utilisateur || "";
    domaine.value = n.domaine || recu.domaine || "";
    pass.value = "";
  } else {
    user.value = nouveau && fiche ? fiche.utilisateur : detache ? "" : n.utilisateur || "";
    domaine.value = nouveau && fiche ? fiche.domaine : detache ? "" : n.domaine || "";
    pass.value = nouveau || detache ? "" : n.mot_de_passe || "";
  }
  pass.placeholder = HERITE && n.recu ? "du dossier" : nouveau && fiche && fiche.a_mot_de_passe ? "du coffre" : "";
  // Champs laissés vides : le dossier les fournit encore, si le réglage le permet.
  user.placeholder = !HERITE && !nom && n.recu && OPTIONS.InheritFolderCredentials !== false
    ? "vide : celui du dossier" : "";
}

/* --- écran de gestion --- */

async function ouvrirIdentifiants(nom) {
  if (MODE_DEMO) { toast("Indisponible en démonstration", false); return; }
  try { await chargerIdentifiants(); }
  catch (err) { toast("Identifiants indisponibles : " + err.message, false); return; }
  fermerMenus();
  $("#idents-recherche").value = "";
  $("#idents").classList.add("open");
  if (nom === undefined || nom === null) nom = IDENTIFIANTS.length ? IDENTIFIANTS[0].nom : "";
  montrerFiche(nom);
}

function fermerIdentifiants() {
  $("#idents").classList.remove("open");
  $("#idents-fiche").innerHTML = "";
}

function rendreCartes() {
  const saisie = $("#idents-recherche").value;
  const vues = IDENTIFIANTS.filter((f) =>
    !saisie || correspondTout([f.nom, f.utilisateur, f.domaine, f.description].join(" "), saisie));
  $("#idents-sub").textContent = IDENTIFIANTS.length
    ? IDENTIFIANTS.length + " enregistré" + (IDENTIFIANTS.length > 1 ? "s" : "") + " · chiffrés dans le coffre"
    : "chiffrés dans le coffre";
  $("#idents-cartes").innerHTML = vues.map((f) => `
    <div class="ident-carte${f.nom === IDENT_CHOISI ? " on" : ""}" data-nom="${echapper(f.nom)}" tabindex="0">
      <span class="ident-rond">${echapper(f.nom.slice(0, 1).toUpperCase())}</span>
      <span class="ident-texte"><b translate="no">${echapper(f.nom)}</b><span>${echapper(compteIdentifiant(f))}</span></span>
      <span class="ident-nombre" title="Connexions et dossiers qui l'utilisent">${f.utilisations.length}</span>
    </div>`).join("") ||
    `<div class="ident-vide">${saisie ? "Aucun résultat" : "Aucun identifiant pour l'instant"}</div>`;
}

function montrerFiche(nom) {
  const fiche = ficheIdentifiant(nom);
  IDENT_CHOISI = fiche ? fiche.nom : "";
  const v = fiche || {};
  const champ = (cle, label, classe) => `
    <label class="champ-formulaire${classe || ""}"><span>${label}</span>
      <input class="inp2" data-ident="${cle}" value="${echapper(v[cle] || "")}" spellcheck="false" autocomplete="off"></label>`;
  const usages = fiche ? fiche.utilisations : [];
  $("#idents-fiche").innerHTML = `
    <div class="ident-titre">
      <span class="ident-rond grand">${fiche ? echapper(fiche.nom.slice(0, 1).toUpperCase()) : "＋"}</span>
      <h3>${fiche ? echapper(fiche.nom) : "Nouvel identifiant"}</h3>
    </div>
    <div class="formulaire">
      ${champ("nom", "Nom", " large")}
      ${champ("utilisateur", "Utilisateur")}
      ${champ("domaine", "Domaine")}
      <div class="champ-formulaire large"><span>Mot de passe</span>
        <div class="ident-secret">
          <input class="inp2" type="password" data-ident="mot_de_passe" autocomplete="new-password" spellcheck="false" aria-label="Mot de passe">
          <div class="btn ghost" data-ident-action="voir">Afficher</div>
          <div class="btn ghost" data-ident-action="copier">Copier</div>
        </div></div>
      ${champ("description", "Description", " large")}
    </div>
    ${fiche ? `<div class="sect">Utilisé par ${usages.length || "aucune connexion"}${usages.length > 1 ? " · une modification vaut pour toutes" : ""}</div>
    <div class="ident-usages">${usages.map((u) => `
      <div class="ident-usage" data-id="${echapper(u.id)}" title="Voir dans l'arbre">
        <span>${u.dossier ? "📁" : "🖥"}</span> <b translate="no">${echapper(u.nom)}</b>
        <span class="ou">${echapper(u.emplacement)}${u.direct ? "" : " · par son dossier"}</span></div>`).join("")}</div>` : ""}
    <div class="ident-pied">
      ${fiche ? '<div class="btn ghost danger" data-ident-action="supprimer">Supprimer</div>' : ""}
      <div class="btn ghost annuler" data-ident-action="annuler">Annuler</div>
      <div class="btn primary" data-ident-action="enregistrer">Enregistrer</div>
    </div>`;
  const secret = $('[data-ident="mot_de_passe"]');
  if (fiche && fiche.a_mot_de_passe) secret.placeholder = "Enregistré · laisser vide pour le garder";
  secret.addEventListener("input", () => { secret.dataset.saisi = "1"; });
  rendreCartes();
  if (!fiche) $('[data-ident="nom"]').focus();
}

async function secretEnregistre() {
  const rep = await apiAppel("POST", "/api/identifiants/secret", { nom: IDENT_CHOISI });
  return rep.mot_de_passe;
}

async function actionIdentifiant(action, bouton) {
  const secret = $('[data-ident="mot_de_passe"]');
  try {
    if (action === "voir") {
      const montrer = secret.type === "password";
      // Le mot de passe affiché n'est pas une saisie : il reste « gardé ».
      if (montrer && !secret.dataset.saisi && IDENT_CHOISI) secret.value = await secretEnregistre();
      if (!montrer && !secret.dataset.saisi) secret.value = "";
      secret.type = montrer ? "text" : "password";
      bouton.textContent = montrer ? "Masquer" : "Afficher";
    } else if (action === "copier") {
      const valeur = secret.dataset.saisi ? secret.value : IDENT_CHOISI ? await secretEnregistre() : "";
      if (!valeur) { toast("Aucun mot de passe à copier", false); return; }
      copierTexte(valeur);
    } else if (action === "annuler") {
      fermerIdentifiants();
    } else if (action === "enregistrer") {
      await enregistrerIdentifiant();
    } else if (action === "supprimer") {
      await supprimerIdentifiant();
    }
  } catch (err) { toast(err.message, false); }
}

async function enregistrerIdentifiant() {
  const lire = (cle) => $(`[data-ident="${cle}"]`).value;
  const secret = $('[data-ident="mot_de_passe"]');
  const nom = lire("nom").trim();
  await apiAppel("POST", "/api/identifiants", {
    ancien: IDENT_CHOISI || null,
    nom,
    utilisateur: lire("utilisateur"),
    domaine: lire("domaine"),
    description: lire("description"),
    mot_de_passe: secret.dataset.saisi ? secret.value : null,
  });
  // Enregistré : la fenêtre se ferme.
  fermerIdentifiants();
  await rafraichirApresIdentifiant();
  toast("Identifiant enregistré");
}

async function supprimerIdentifiant() {
  const fiche = ficheIdentifiant(IDENT_CHOISI);
  if (!fiche) return;
  const noms = fiche.utilisations.map((u) => "• " + u.nom + (u.emplacement ? " (" + u.emplacement + ")" : ""));
  const liste = noms.slice(0, 12).join("\n") + (noms.length > 12 ? "\n… et " + (noms.length - 12) + " autres" : "");
  const texte = noms.length
    ? "Il est utilisé par :\n" + liste + "\n\nLeur utilisateur et leur mot de passe seront effacés. Supprimer « " + fiche.nom + " » ?"
    : "Supprimer « " + fiche.nom + " » ? Aucune connexion ne l'utilise.";
  const oui = confirmer("Supprimer l'identifiant", texte);
  $("#modal-text").style.whiteSpace = "pre-line";
  if (!(await oui)) return;
  await apiAppel("POST", "/api/identifiants/supprimer", { nom: fiche.nom });
  await rafraichirApresIdentifiant();
  montrerFiche(IDENTIFIANTS.length ? IDENTIFIANTS[0].nom : "");
  toast("Identifiant supprimé");
}

/** L'arbre et le panneau reprennent les noms à jour. */
async function rafraichirApresIdentifiant() {
  await chargerEtat();
  await chargerIdentifiants();
  const n = SELECTION && trouverNoeud(SELECTION.id);
  if (n) remplirProps(n);
}

function brancherIdentifiants() {
  $("#idents-close").addEventListener("click", fermerIdentifiants);
  $("#idents-nouveau").addEventListener("click", () => montrerFiche(""));
  $("#idents-recherche").addEventListener("input", rendreCartes);
  $("#idents-cartes").addEventListener("click", (e) => {
    const carte = e.target.closest(".ident-carte");
    if (carte) montrerFiche(carte.dataset.nom);
  });
  $("#idents-cartes").addEventListener("keydown", (e) => {
    const carte = e.target.closest(".ident-carte");
    if (carte && e.key === "Enter") montrerFiche(carte.dataset.nom);
  });
  $("#idents-fiche").addEventListener("click", (e) => {
    const bouton = e.target.closest("[data-ident-action]");
    if (bouton) { actionIdentifiant(bouton.dataset.identAction, bouton); return; }
    const usage = e.target.closest(".ident-usage");
    if (!usage) return;
    const n = trouverNoeud(usage.dataset.id);
    if (!n) return;
    fermerIdentifiants();
    for (let p = trouverParent(n.id); p && p !== ETAT.arbre; p = trouverParent(p.id)) p.deplie = true;
    remplirProps(n);
    rendreArbre($("#search").value);
  });
  $("#idents-fiche").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && e.target.matches("input")) actionIdentifiant("enregistrer");
  });
  $("#f-ident").addEventListener("change", () => { if (SELECTION) majChampsIdentifiant(SELECTION); });
  $("#f-herite").addEventListener("click", () => {
    if (!SELECTION) return;
    HERITE = !HERITE;
    majChampsIdentifiant(SELECTION);
    marquerModifie(true);
  });
  $("#ident-gerer").addEventListener("click", () =>
    ouvrirIdentifiants($("#f-ident").value || null));
}

