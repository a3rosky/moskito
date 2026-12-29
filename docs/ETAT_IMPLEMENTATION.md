# Prise de main à distance — état d'implémentation

1.5.0 déclarée finale le 2026-12-28 ; correctifs 1.5.1 et 1.5.2 le 2026-12-29 ;
1.5.3 (fichiers SFTP, coffre et identifiants, palette, vue partagée) préparée le même jour, sans
changement pour la prise de main.

La prise de main à distance (Take Control) est **retirée de la 1.5.0** : agent,
relais et onglet ne sont plus dans l'application ni dans les paquets. Elle sera
reconçue pour la 1.6.0 — voir [`ROADMAP.md`](../ROADMAP.md).

L'ancien code (protocole 2, Linux/X11) n'est pas publié.

Les connexions « Take Control » d'un fichier existant sont conservées avec leurs
réglages (`Tc.*`) ; elles ne peuvent pas être ouvertes.
