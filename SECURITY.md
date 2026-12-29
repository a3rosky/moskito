# Sécurité

## Signalement d'une vulnérabilité

Utilisez le **[report privé de vulnérabilités GitHub](https://github.com/a3rosky/moskito/security/advisories/new)**
(*Security → Report a vulnerability*). Aucun compte ni e-mail particulier n'est requis
au-delà de votre compte GitHub, et l'échange reste confidentiel jusqu'à la correction.

Merci de décrire : la version concernée, le scénario de reproduction, l'impact
estimé, et — si vous en avez une — la proposition de correction.

## Versions supportées

| Version | Supportée |
|---|---|
| 1.5.x | ✅ |
| antérieures | ❌ (mise à jour recommandée) |

## Modèle de sécurité

- **Coffre** : connexions et mots de passe sont dans un seul fichier chiffré,
  `moskito.dat` (AES-256-GCM, clé dérivée du mot de passe par Argon2id). Le mot de
  passe du coffre n'est pas récupérable. Un coffre partagé créé avant la 1.5.3
  garde l'ancienne dérivation (PBKDF2) jusqu'à ce que vous le renforciez.
- **API locale** : l'interface parle à un serveur qui n'écoute que sur
  la boucle locale (`127.0.0.1` et `::1`) ; un jeton tiré à chaque lancement est exigé sur les routes d'API
  et les WebSockets.
- **Mémorisation 30 jours** (facultative) : le mot de passe est confié au
  trousseau du système (service de secrets sous Linux, gestionnaire
  d'identification sous Windows). Un programme lancé sous votre compte, trousseau
  ouvert, peut le demander.
- **Verrouillage** : les sessions distantes restent ouvertes mais ne reçoivent
  plus ni clavier ni souris. Un transfert de fichiers déjà lancé se termine.
- **Synchronisation** : les données sont chiffrées **côté client** ; le serveur de
  synchro ne voit que du chiffré et exige un jeton, écrit sur le poste chiffré
  par le mot de passe du coffre (en clair seulement entre sa saisie à la main
  dans `options.json` et l'ouverture suivante). Un serveur qui redonne une
  version déjà remplacée est refusé ; il reste maître de ne rien donner de neuf.
- **Export** : un `confCons.xml` contenant les mots de passe est chiffré en
  entier ; un export lisible n'en contient aucun.
- **Clés des serveurs SSH** : vérifiées avant tout envoi d'identifiants. La clé
  acceptée est enregistrée avec la connexion ; une clé différente est signalée.
- **Transit** : SSH et RDP sont chiffrés ; Telnet ne l'est pas.

## Limites connues

- **SSH : à la première connexion, la clé est acceptée sur votre parole.**
  Comparez l'empreinte affichée avec celle du serveur si le réseau n'est pas sûr.
- **RDP : à la première connexion, un certificat non vérifiable est accepté sur
  votre parole** (serveurs auto-signés). Son empreinte est enregistrée et un
  changement est signalé. « Accepter sans vérifier », dans les propriétés de la
  connexion, ne protège pas contre une interception du mot de passe.
- Les fichiers d'une ancienne installation (`connections.xml`, `vault.enc`) sont
  conservés en `.bak` après leur reprise : les supprimer une fois le coffre vérifié.
- Protégez votre compte système : quiconque peut l'utiliser pendant que le coffre
  est ouvert accède aux connexions.
