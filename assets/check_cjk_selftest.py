"""Self-test for assets/check_cjk.py. Plants a CJK char that is not in the
subset list at a chosen spot, expects pass/fail, and always restores."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

root = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent
checker = root / "assets" / "check_cjk.py"
py = sys.executable
env = dict(os.environ, PYTHONUTF8="1")
PLANT = "\u9f98"  # 龘 — not in CJK_TEXT, not used anywhere


def run() -> tuple[int, str]:
    r = subprocess.run([py, str(checker)], capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
    return r.returncode, (r.stdout + r.stderr).strip()


def with_patched(path: Path, transform, label: str, expect: int):
    orig = path.read_bytes()
    try:
        text = orig.decode("utf-8")
        patched = transform(text)
        assert patched != text, f"{label}: patch did not change the file"
        path.write_bytes(patched.encode("utf-8"))
        code, out = run()
        status = "OK " if code == expect else "BAD"
        print(f"{status} {label}: exit {code} (expected {expect})")
        if code != expect:
            print("    " + out.replace("\n", "\n    "))
        return code == expect
    finally:
        path.write_bytes(orig)


def before_tests(text: str) -> str:
    """Insert right before the first #[cfg(test)] — i.e. in real code."""
    i = text.find("#[cfg(test)]")
    assert i > 0
    return text[:i] + f'#[allow(dead_code)]\nconst _PLANT: &str = "{PLANT}";\n' + text[i:]


def inside_tests(text: str) -> str:
    """Append at the very end — inside the test module."""
    return text + f'\n    #[test]\n    fn _plant() {{ let _ = "{PLANT}"; }}\n'


def in_comment(text: str) -> str:
    i = text.find("#[cfg(test)]")
    return text[:i] + f"// {PLANT}\n" + text[i:]


app = root / "src" / "app.rs"
ok = True
code, out = run()
print(f"{'OK ' if code == 0 else 'BAD'} clean tree: exit 0\n    {out}")
ok &= code == 0
ok &= with_patched(app, before_tests, "unlisted char in real UI code", 1)
ok &= with_patched(app, inside_tests, "unlisted char inside #[cfg(test)]", 0)
ok &= with_patched(app, in_comment, "unlisted char inside a // comment", 0)
# A protocol-layer file must be ignored even outside tests.
core = root / "src" / "core" / "protocol.rs"
ok &= with_patched(core, lambda t: t + f'\n#[allow(dead_code)]\nconst _PLANT: &str = "{PLANT}";\n', "unlisted char in core/ (not UI)", 0)

# The "scans nothing" guard: point the checker at an empty tree.
empty = Path(tempfile.gettempdir()) / "check_cjk_empty_repo"
(empty / "assets").mkdir(parents=True, exist_ok=True)
(empty / "assets" / "subset.py").write_text('CJK_TEXT = """\u666e"""\n', encoding="utf-8")
(empty / "assets" / "check_cjk.py").write_bytes(checker.read_bytes())
(empty / "src" / "core").mkdir(parents=True, exist_ok=True)
(empty / "src" / "core" / "x.rs").write_text("fn f() {}\n", encoding="utf-8")
r = subprocess.run([py, str(empty / "assets" / "check_cjk.py")], capture_output=True, text=True, encoding="utf-8", errors="replace", env=env)
print(f"{'OK ' if r.returncode == 1 else 'BAD'} only non-UI files present: exit {r.returncode} (expected 1)\n    {r.stdout.strip()}")
ok &= r.returncode == 1

print("ALL OK" if ok else "SOME FAILED")
sys.exit(0 if ok else 1)
