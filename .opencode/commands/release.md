---
description: Préparer une release GitHub (version, notes, tag, artefacts)
---

Prépare la release $ARGUMENTS de Moskito.

Checklist : CI verte sur les deux jobs (Linux + Windows) → notes de release en
français, intitulés **multiplateforme**, strictement anonymisées (skill
`anonymisation`) → tag versionné → artefacts (`deb`, `rpm`, `zip` Windows) attachés
via `gh release`. Ne publie jamais rien qui contienne un identifiant, un nom de
client, une machine ou un chemin utilisateur.
