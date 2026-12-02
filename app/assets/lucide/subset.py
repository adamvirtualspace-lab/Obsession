"""Makes lucide-subset.ttf: the Lucide font cut down to the glyphs that
app/src/icons.rs names (each '\\u{e…}' in it).

Needs fontTools (pip install fonttools) and the full font from the npm
package lucide-static (see README.md here for the version):

    python app/assets/lucide/subset.py path/to/lucide.ttf

Run from the repository root; writes app/assets/lucide/lucide-subset.ttf.
"""

import re
import sys
from pathlib import Path

from fontTools import subset
from fontTools.ttLib import TTFont

HERE = Path(__file__).resolve().parent
ICONS = HERE.parent.parent / "src" / "icons.rs"
OUT = HERE / "lucide-subset.ttf"


def main() -> None:
    full = Path(sys.argv[1])
    source = ICONS.read_text(encoding="utf-8")
    codes = sorted({int(c, 16) for c in re.findall(r"'\\u\{([0-9a-fA-F]+)\}'", source)})
    if not codes:
        sys.exit(f"no glyphs found in {ICONS}")
    cmap = TTFont(full).getBestCmap()
    missing = [hex(c) for c in codes if c not in cmap]
    if missing:
        sys.exit(f"not in {full}: {', '.join(missing)}")

    options = subset.Options()
    options.layout_features = []
    options.name_IDs = ["*"]  # keep the family name ("lucide") and copyright
    options.notdef_outline = True
    options.hinting = False
    font = subset.load_font(str(full), options)
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=codes)
    subsetter.subset(font)
    subset.save_font(font, str(OUT), options)
    print(f"{len(codes)} glyphs -> {OUT} ({OUT.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
