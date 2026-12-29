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
  `moskito.dat` (AES-256-GCM, clé dérivée du mot de passe par PBKDF2). Le mot de
  passe du coffre n'est pas récupérable.
- **API locale** : l'interface parle à un serveur qui n'écoute que sur
  `127.0.0.1` ; un jeton tiré à chaque lancement est exigé sur les routes d'API
  et les WebSockets.
- **Mémorisation 30 jours** (facultative) : le mot de passe est seulement
  **obscurci** dans le profil. Qui lit votre compte peut le retrouver.
- **Synchronisation** : les données sont chiffrées **côté client** ; le serveur de
  synchro ne voit que du chiffré et exige un jeton.
- **Export** : un `confCons.xml` contenant les mots de passe est chiffré en
  entier ; un export lisible n'en contient aucun.
- **Clés des serveurs SSH** : vérifiées avant tout envoi d'identifiants. La clé
  acceptée est enregistrée avec la connexion ; une clé différente est signalée.
- **Transit** : SSH et RDP sont chiffrés ; Telnet ne l'est pas.

## Limites connues

- **SSH : à la première connexion, la clé est acceptée sur votre parole.**
  Comparez l'empreinte affichée avec celle du serveur si le réseau n'est pas sûr.
- **RDP : par défaut, un certificat non vérifiable est accepté.** Les propriétés
  de la connexion permettent d'avertir, de demander ou de refuser.
- Les fichiers d'une ancienne installation (`connections.xml`, `vault.enc`) sont
  conservés en `.bak` après leur reprise : les supprimer une fois le coffre vérifié.
- Protégez votre compte système : quiconque peut l'utiliser pendant que le coffre
  est ouvert accède aux connexions.
