#!/usr/bin/env python3
"""Génère les assets graphiques de Moskito à partir de moskito-logo.png (racine).

- Logo à fond transparent (suppression du liseret blanc autour du bloc bleu),
  avec dé-contamination des pixels de bord (dé-mélange blanc/couleur du bloc).
- Assets/moskito-logo.png (RGBA) et Assets/moskito.ico (16→256 px).
- Icônes d'arbre : Moskito (racine), Folder (dossiers), VNC (tuile assortie).
- Icônes hicolor du packaging (deb/rpm/flatpak, 48 et 256 px).
- Regénère EmbeddedIcons.cs (liste des icônes proposées à l'édition).

Usage : python3 tools/make-assets.py   (depuis la racine du dépôt)
"""

from __future__ import annotations

import math
import os
import struct
import sys
from collections import deque

from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOGO_SRC = os.path.join(ROOT, "moskito-logo.png")

ASSETS = os.path.join(ROOT, "src", "Moskito", "Assets")
ICONS = os.path.join(ASSETS, "Icons")
ICONS16 = os.path.join(ASSETS, "Icons16")
ICONS32 = os.path.join(ASSETS, "Icons32")

DEB_ICONS = os.path.join(ROOT, "packaging", "deb", "usr", "share", "icons", "hicolor")
FLATPAK = os.path.join(ROOT, "packaging", "flatpak")

ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]


# --------------------------------------------------------------------------- #
# ICO (entrées PNG, supportées depuis Vista / Avalonia)
# --------------------------------------------------------------------------- #

def write_ico(path: str, master: Image.Image, sizes=ICO_SIZES) -> None:
    entries = []
    for size in sizes:
        img = master.resize((size, size), Image.LANCZOS)
        import io
        buf = io.BytesIO()
        img.save(buf, format="PNG")
        entries.append((size, buf.getvalue()))

    with open(path, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, len(entries)))
        offset = 6 + 16 * len(entries)
        for size, data in entries:
            dim = 0 if size >= 256 else size
            f.write(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset))
            offset += len(data)
        for _, data in entries:
            f.write(data)


# --------------------------------------------------------------------------- #
# Logo : fond blanc -> transparent, sans liseret
# --------------------------------------------------------------------------- #

def transparent_logo(src_path: str) -> Image.Image:
    """RGBA : le bloc bleu est conservé opaque, le blanc extérieur devient
    transparent. Les pixels de bord (mélange blanc/bleu) sont « dé-mélangés »
    pour ne laisser aucun liseret blanc sur fond sombre."""
    rgb = Image.open(src_path).convert("RGB")
    w, h = rgb.size
    px = rgb.load()

    def dist_white(x: int, y: int) -> float:
        r, g, b = px[x, y]
        return math.sqrt((255 - r) ** 2 + (255 - g) ** 2 + (255 - b) ** 2)

    # Masque binaire : blanc (atteignable depuis les bords) vs bloc.
    thr = 128.0
    outside = [[False] * w for _ in range(h)]
    queue: deque[tuple[int, int]] = deque()
    for x in range(w):
        for y in (0, h - 1):
            if dist_white(x, y) < thr:
                outside[y][x] = True
                queue.append((x, y))
    for y in range(h):
        for x in (0, w - 1):
            if dist_white(x, y) < thr:
                outside[y][x] = True
                queue.append((x, y))
    while queue:
        x, y = queue.popleft()
        for nx, ny in ((x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)):
            if 0 <= nx < w and 0 <= ny < h and not outside[ny][nx] \
                    and dist_white(nx, ny) < thr:
                outside[ny][nx] = True
                queue.append((nx, ny))

    # Couverture anti-aliasée : flou du masque de forme (1 = bloc, 0 = fond).
    shape = Image.new("L", (w, h))
    shape.putdata([0 if outside[y][x] else 255 for y in range(h) for x in range(w)])
    coverage = shape.filter(ImageFilter.GaussianBlur(radius=1.0))

    out = Image.new("RGBA", (w, h))
    opx = out.load()
    cpx = coverage.load()
    for y in range(h):
        for x in range(w):
            a = cpx[x, y] / 255.0
            r, g, b = px[x, y]
            if a <= 0.02:
                opx[x, y] = (0, 0, 0, 0)
                continue
            if a >= 0.98:
                opx[x, y] = (r, g, b, 255)
                continue
            # Dé-mélange : C = a*S + (1-a)*255  =>  S = (C - (1-a)*255) / a
            sr = round(max(0, min(255, (r - (1 - a) * 255) / a)))
            sg = round(max(0, min(255, (g - (1 - a) * 255) / a)))
            sb = round(max(0, min(255, (b - (1 - a) * 255) / a)))
            opx[x, y] = (sr, sg, sb, round(a * 255))
    return out


# --------------------------------------------------------------------------- #
# Icônes dessinées (même esprit que les tuiles de l'ensemble mRemoteNG)
# --------------------------------------------------------------------------- #

def draw_folder() -> Image.Image:
    """Dossier plat jaune, lisible dès 16 px."""
    S = 512
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)

    back = (224, 157, 55, 255)      # dos + languette
    front_top = (255, 205, 84, 255)
    front_bottom = (243, 166, 39, 255)
    outline = (196, 137, 40, 255)

    # Dos + languette (coins supérieurs arrondis)
    d.rounded_rectangle((40, 96, 472, 428), radius=26, fill=back)
    d.rounded_rectangle((40, 60, 240, 180), radius=26, fill=back)
    d.rectangle((40, 140, 240, 200), fill=back)

    # Panneau avant avec dégradé vertical doux
    front = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    fd = ImageDraw.Draw(front)
    fd.rounded_rectangle((40, 170, 472, 432), radius=26, fill=front_top)
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(170, 432):
        t = (y - 170) / 262
        col = tuple(round(front_top[i] + (front_bottom[i] - front_top[i]) * t) for i in range(3))
        gd.line((40, y, 472, y), fill=col + (255,))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((40, 170, 472, 432), radius=26, fill=255)
    im.paste(grad, (0, 0), mask)

    # Contour discret sur les deux formes
    d.rounded_rectangle((40, 96, 472, 428), radius=26, outline=outline, width=6)
    d.rounded_rectangle((40, 60, 240, 180), radius=26, outline=outline, width=6)
    d.rounded_rectangle((40, 170, 472, 432), radius=26, outline=outline, width=6)

    # Liseret clair en haut du panneau avant
    d.rounded_rectangle((58, 186, 454, 214), radius=14, fill=(255, 226, 130, 255))
    return im


def _font(size: int) -> ImageFont.FreeTypeFont:
    for name in ("DejaVuSans-Bold.ttf", "LiberationSans-Bold.ttf", "Arial Bold.ttf"):
        try:
            return ImageFont.truetype(name, size)
        except OSError:
            continue
    return ImageFont.load_default()


def draw_tile(letters: str, top: tuple, bottom: tuple) -> Image.Image:
    """Tuile à lettres façon ensemble mRemoteNG (dégradé + gloss + lettres blanches)."""
    S = 512
    im = Image.new("RGBA", (S, S), (0, 0, 0, 0))

    # Dégradé vertical du corps
    grad = Image.new("RGBA", (S, S))
    gd = ImageDraw.Draw(grad)
    for y in range(S):
        t = y / (S - 1)
        col = tuple(round(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
        gd.line((0, y, S, y), fill=col + (255,))
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((18, 18, 494, 494), radius=72, fill=255)
    im.paste(grad, (0, 0), mask)

    # Gloss haut (translucide — alpha porté par le calque, pas par les pixels)
    gloss_alpha = Image.new("L", (S, S), 0)
    ga = ImageDraw.Draw(gloss_alpha)
    for y in range(30, 252):
        a = round(70 * (1 - (y - 30) / 222))
        ga.line((24, y, 488, y), fill=a)
    gloss_mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(gloss_mask).rounded_rectangle((22, 22, 490, 252), radius=64, fill=255)
    gloss_alpha = Image.composite(gloss_alpha, Image.new("L", (S, S), 0), gloss_mask)
    gloss = Image.new("RGBA", (S, S), (255, 255, 255, 0))
    gloss.putalpha(gloss_alpha)
    im = Image.alpha_composite(im, gloss)

    # Contour sombre
    d = ImageDraw.Draw(im)
    d.rounded_rectangle((18, 18, 494, 494), radius=72,
                        outline=(0, 0, 0, 70), width=8)

    # Lettres blanches centrées, dimensionnées pour tenir dans la tuile
    font = _font(240)
    while font.size > 60:
        l, t, r, b = d.textbbox((0, 0), letters, font=font)
        if r - l <= S * 0.72 and b - t <= S * 0.50:
            break
        font = _font(font.size - 10)
    l, t, r, b = d.textbbox((0, 0), letters, font=font)
    x = (S - (r - l)) / 2 - l
    y = (S - (b - t)) / 2 - t
    d.text((x + 6, y + 10), letters, font=font, fill=(0, 0, 0, 90))
    d.text((x, y), letters, font=font, fill=(255, 255, 255, 255))
    return im


# --------------------------------------------------------------------------- #
# Génération des fichiers
# --------------------------------------------------------------------------- #

def save_icon_set(name: str, master: Image.Image) -> None:
    """Écrit Assets/Icons/<name>.ico + Icons16/32 + EmbeddedIcons compat."""
    file = name.replace(" ", "_")
    write_ico(os.path.join(ICONS, file + ".ico"), master)
    master.resize((16, 16), Image.LANCZOS).save(os.path.join(ICONS16, file + ".png"))
    master.resize((32, 32), Image.LANCZOS).save(os.path.join(ICONS32, file + ".png"))


def write_embedded_icons() -> None:
    names = sorted(
        (os.path.splitext(f)[0].replace("_", " ") for f in os.listdir(ICONS)
         if f.lower().endswith(".ico")),
        key=str.lower,
    )
    lines = ["        " + '"' + n + '",' for n in names]
    body = "\n".join(lines).rstrip(",")
    content = f"""// Généré par tools/make-assets.py à partir de src/Moskito/Assets/Icons/*.ico —
// ne pas éditer à la main (relancer le script si des icônes sont ajoutées/retirées).
namespace Moskito;

public static class EmbeddedIcons
{{
    public static readonly string[] Names =
    [
{body}
    ];
}}
"""
    with open(os.path.join(ROOT, "src", "Moskito", "EmbeddedIcons.cs"), "w") as f:
        f.write(content)


def main() -> int:
    if not os.path.exists(LOGO_SRC):
        print("moskito-logo.png introuvable à la racine du dépôt", file=sys.stderr)
        return 1

    print("1. Logo à fond transparent…")
    logo = transparent_logo(LOGO_SRC)
    logo.save(os.path.join(ASSETS, "moskito-logo.png"))

    print("2. Icône de fenêtre / application (moskito.ico)…")
    write_ico(os.path.join(ASSETS, "moskito.ico"), logo)

    print("3. Icônes hicolor du packaging (48 + 256 px)…")
    for size in (48, 256):
        img = logo.resize((size, size), Image.LANCZOS)
        img.save(os.path.join(DEB_ICONS, f"{size}x{size}", "apps", "moskito.png"))
        img.save(os.path.join(FLATPAK, f"moskito-{size}.png"))

    print("4. Icônes d'arbre : Moskito, Folder, VNC…")
    save_icon_set("Moskito", logo)
    save_icon_set("Folder", draw_folder())
    save_icon_set("VNC", draw_tile("VNC", (124, 108, 231), (78, 62, 176)))

    print("5. EmbeddedIcons.cs…")
    write_embedded_icons()

    print("Terminé.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
