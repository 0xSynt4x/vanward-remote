"""Fail if UI source uses a CJK char missing from the font subset list.

A missing glyph renders as tofu (this bit us once with the two chars for
"tomorrow" in the reserve target line). CI runs this before building;
run it locally after adding UI strings:

    python assets/check_cjk.py
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


def main() -> int:
    subset = (ROOT / "assets" / "subset.py").read_text(encoding="utf-8")
    m = re.search(r'CJK_TEXT = """(.*?)"""', subset, re.S)
    if not m:
        print("CJK_TEXT not found in assets/subset.py")
        return 1
    have = set(m.group(1))

    missing = {}
    for path in (ROOT / "desktop" / "src").rglob("*.rs"):
        for lineno, line in enumerate(
            path.read_text(encoding="utf-8").splitlines(), 1
        ):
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
    print("CJK subset list covers all UI strings.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
