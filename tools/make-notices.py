#!/usr/bin/env python3
"""Régénère THIRD-PARTY-LICENSES.txt : les licences des dépendances Rust, jointes
aux paquets publiés. À relancer quand Cargo.lock change."""
import hashlib
import json
import pathlib
import re
import shutil
import subprocess

RACINE = pathlib.Path(__file__).resolve().parent.parent
CARGO = shutil.which("cargo") or str(pathlib.Path.home() / ".cargo/bin/cargo")
PREFIXES = ("license", "licence", "copying", "notice", "unlicense", "copyright")

meta = json.loads(subprocess.check_output(
    [CARGO, "metadata", "--format-version", "1", "--locked"], cwd=RACINE))
paquets = sorted((p for p in meta["packages"] if p["source"]),
                 key=lambda p: (p["name"], p["version"]))

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy of
this software and associated documentation files (the "Software"), to deal in
the Software without restriction, including without limitation the rights to
use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of
the Software, and to permit persons to whom the Software is furnished to do so,
subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS
FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER
IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN
CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."""

liste, textes, sans_texte = [], {}, []
for p in paquets:
    nom = f'{p["name"]} {p["version"]}'
    source = p["repository"] or f'https://crates.io/crates/{p["name"]}'
    liste.append(f'- {nom} — {p["license"] or "voir le texte joint"} — {source}')
    dossier = pathlib.Path(p["manifest_path"]).parent
    fichiers = [f for f in dossier.rglob("*")
                if f.is_file() and f.name.lower().startswith(PREFIXES)
                and f.suffix.lower() not in (".rs", ".toml")]
    if not fichiers:
        auteurs = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in p["authors"])
        sans_texte.append(nom + (f" (auteurs : {auteurs})" if auteurs else ""))
    for f in sorted(fichiers):
        texte = f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        cle = hashlib.sha256(" ".join(texte.split()).encode()).hexdigest()
        textes.setdefault(cle, (texte, []))[1].append(nom)

sortie = [
    "Composants tiers inclus dans Moskito",
    "====================================",
    "",
    "Le code de Moskito est sous GPL version 2 ou ultérieure. Ces paquets intègrent",
    "des composants sous Apache 2.0 : ils sont donc distribués selon la GPL version 3",
    "(fichier GPL-3.0.txt). Les composants ci-dessous gardent chacun leur licence ;",
    "leur code source est disponible à l'adresse indiquée.",
    "",
    *liste,
]
for texte, noms in sorted(textes.values(), key=lambda t: t[1][0]):
    sortie += ["", "-" * 72, "Pour : " + ", ".join(dict.fromkeys(noms)), "-" * 72, "", texte]
apache = max((t for t in textes.values() if "Apache License" in t[0][:200]
              and "END OF TERMS AND CONDITIONS" in t[0]), key=lambda t: len(t[1]))[0]
sortie += ["", "=" * 72,
           "Composants publiés sans fichier de licence : les textes de leur licence",
           "déclarée (voir la liste ci-dessus) suivent.", "=" * 72, "",
           *sans_texte, "", "--- Apache License 2.0 ---", "", apache,
           "", "--- Licence MIT ---", "", "Copyright (c) les auteurs du composant", "", MIT]
(RACINE / "THIRD-PARTY-LICENSES.txt").write_text("\n".join(sortie) + "\n", encoding="utf-8")
print(f"{len(paquets)} composants, {len(textes)} textes, {len(sans_texte)} sans fichier")
