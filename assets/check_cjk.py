"""Fail if UI source uses a CJK char missing from the font subset list.

A missing glyph renders as tofu (this bit us once with the two chars for
"tomorrow" in the reserve target line). Run it after adding UI strings:

    python assets/check_cjk.py

Only the UI layer is scanned (main.rs and its modules). The protocol and
connection layers never draw text, and `#[cfg(test)]` blocks are skipped
because test fixtures ("浴室", "普通日志") are not UI strings.

When fontTools is available (CI installs it), the embedded font itself is
also checked: every char in CJK_TEXT must exist in assets/cjk.ttf, so
editing the list without re-running subset.py fails here instead of
shipping tofu.
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"

# Not part of the UI module tree.
SKIP_DIRS = {"core", "runtime", "bin"}
SKIP_FILES = {"lib.rs"}


def strip_tests(text: str) -> str:
    """Drop everything from the first `#[cfg(test)]` to the end of the file.
    Every module in this crate keeps its tests last, so a prefix cut is
    enough (and errs on the side of scanning less test-only text)."""
    idx = text.find("#[cfg(test)]")
    return text if idx < 0 else text[:idx]


def main() -> int:
    subset = (ROOT / "assets" / "subset.py").read_text(encoding="utf-8")
    m = re.search(r'CJK_TEXT = """(.*?)"""', subset, re.S)
    if not m:
        print("CJK_TEXT not found in assets/subset.py")
        return 1
    have = set(m.group(1))

    if not SRC.is_dir():
        print(f"source dir not found: {SRC}")
        return 1

    missing = {}
    scanned = 0
    files = 0
    for path in sorted(SRC.rglob("*.rs")):
        rel = path.relative_to(SRC)
        if rel.parts[0] in SKIP_DIRS or path.name in SKIP_FILES:
            continue
        files += 1
        for lineno, line in enumerate(
            strip_tests(path.read_text(encoding="utf-8")).splitlines(), 1
        ):
            scanned += 1
            code = line.split("//", 1)[0]
            for ch in code:
                if "\u4e00" <= ch <= "\u9fff" and ch not in have:
                    missing.setdefault(ch, []).append(
                        f"{path.relative_to(ROOT)}:{lineno}"
                    )

    if missing:
        print("CJK chars used in UI but missing from assets/subset.py CJK_TEXT:")
        for ch, places in sorted(missing.items()):
            print(f"  {ch}  {', '.join(places[:4])}")
        print("Add them to CJK_TEXT and re-run assets/subset.py.")
        return 1
    # Guard against the scan silently covering nothing (it once pointed at a
    # directory that had been removed and still reported success).
    if files == 0 or scanned == 0:
        print(f"no UI source found under {SRC} — refusing to pass")
        return 1
    print(f"CJK subset list covers all UI strings ({files} files, {scanned} lines scanned).")

    try:
        from fontTools.ttLib import TTFont
    except ImportError:
        print("fontTools not installed — skipping embedded-font glyph check.")
        return 0
    font_path = ROOT / "assets" / "cjk.ttf"
    if not font_path.is_file():
        print(f"embedded font not found: {font_path}")
        return 1
    cmap = TTFont(font_path).getBestCmap()
    no_glyph = sorted(
        {ch for ch in have if "\u4e00" <= ch <= "\u9fff" and ord(ch) not in cmap}
    )
    if no_glyph:
        print(
            "chars in CJK_TEXT but missing from assets/cjk.ttf: "
            + "".join(no_glyph)
        )
        print("Re-run assets/subset.py to regenerate the font.")
        return 1
    print("Embedded font contains every char in CJK_TEXT.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
