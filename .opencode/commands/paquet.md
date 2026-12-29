---
description: Republier les paquets (deb, RPM, archive Linux, Windows) depuis l'état courant
---

Republie les paquets Moskito : $ARGUMENTS

Ordre : `tools/make-assets.py` si logo ou icônes touchés → tests et clippy →
`packaging/rust/build-linux.sh` et `packaging/rust/build-windows.ps1` (ou
`build-windows-cross.sh` depuis Linux). Voir `docs/rust-packaging.md`.
