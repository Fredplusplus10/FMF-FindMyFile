"""Builds the installers without paths of this computer, and refuses to finish if any is left.

    python scripts/release.py                  build, check, write SHA256SUMS.txt
    python scripts/release.py --check FILE...  only check these files

The check looks inside the NSIS installer too: it is compressed, so a plain search finds nothing.
Nothing is published or signed. Findings are reported without printing the private value.
"""

import getpass
import hashlib
import lzma
import os
import platform
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
HOME = Path.home()
CARGO = Path(os.environ.get("CARGO_HOME", HOME / ".cargo"))
RUSTUP = Path(os.environ.get("RUSTUP_HOME", HOME / ".rustup"))
# Apart from everyday builds, which do keep the paths of this computer.
TARGET = ROOT / "target" / "dist"
OUT = TARGET / "release"

# Names a profile folder may have without saying who built the file.
NEUTRAL = {"public", "default", "all users", "runner", "user", "username", "name"}
PROFILE = re.compile(rb"(?:[a-z]:[\\/]{1,2}users[\\/]{1,2}|/home/|/users/)([a-z0-9._ -]{2,40})[\\/]", re.I)
SECRETS = re.compile(rb"-----BEGIN [A-Z ]*PRIVATE KEY-----|\bgh[pousr]_[A-Za-z0-9]{36}|\bAKIA[0-9A-Z]{16}\b")


def private_words():
    """What identifies this computer, as it could be written inside a file."""
    words = {"user name": getpass.getuser(), "computer name": platform.node()}
    for label, path in {"profile": HOME, "project": ROOT, "cargo": CARGO, "rustup": RUSTUP}.items():
        words[f"{label} path"] = str(path)
        words[f"{label} path (/)"] = path.as_posix()
        words[f"{label} path (escaped)"] = str(path).replace("\\", "\\\\")
    # Shorter names would match by chance.
    return {label: word.lower() for label, word in words.items() if len(word) >= 5}


def findings(data, words):
    """Kinds of private data in these bytes, with their position and never their value."""
    found = []
    low = data.lower()
    wide = low.replace(b"\0", b"")  # UTF-16 text, as Windows resources store it
    for text, view in (("", low), (" (UTF-16)", wide)):
        for label, word in words.items():
            at = view.find(word.encode())
            if at >= 0 and not (text and any(f.startswith(f"{label} at") for f in found)):
                found.append(f"{label} at {at}{text}")
        for m in PROFILE.finditer(view):
            if m[1].decode().lower() not in NEUTRAL:
                found.append(f"profile folder of somebody at {m.start()}{text}")
                break
    if m := SECRETS.search(data):
        found.append(f"secret at {m.start()}")
    return found


def nsis_payload(data):
    """Everything a solid LZMA NSIS installer carries, or None if the file is not an installer."""
    mark = data.find(b"\xef\xbe\xad\xdeNullsoftInst")
    if mark < 0:
        return None
    start = mark + 24  # signature (16), header length, data length
    props, dictionary = data[start], struct.unpack_from("<I", data, start + 1)[0]
    if props >= 225:
        raise ValueError("installer with an unknown compression: it cannot be checked")
    lzma1 = {"id": lzma.FILTER_LZMA1, "dict_size": dictionary, "lc": props % 9, "lp": props // 9 % 5, "pb": props // 45}
    payload = lzma.LZMADecompressor(lzma.FORMAT_RAW, filters=[lzma1]).decompress(data[start + 5 :])
    if len(payload) < len(data) // 2:
        raise ValueError("installer that could not be read whole: it cannot be checked")
    return payload


def check(files, inside=None):
    """True if no file has private data. `inside`: bytes the installers must carry unchanged."""
    words, clean = private_words(), True
    for file in files:
        data = Path(file).read_bytes()
        parts = {"": data}
        if payload := nsis_payload(data):
            parts[" › contents"] = payload
            if inside and inside not in payload:
                print(f"FAIL  {Path(file).name}: the program inside is not the one that was checked")
                clean = False
        for part, content in parts.items():
            found = findings(content, words)
            clean &= not found
            print(f"{'FAIL' if found else 'ok  '}  {Path(file).name}{part} ({len(content):,} bytes)", *found, sep="\n        ")
    return clean


def build(extra):
    """Compiler flags that replace the folders of this computer with neutral names."""
    # The last matching prefix wins, so the widest goes first.
    prefixes = {HOME: "/home", RUSTUP: "/rustup", CARGO: "/cargo", ROOT: "/findmyfile"}
    flags = [f"--remap-path-prefix={path}={name}" for path, name in prefixes.items()]
    env = os.environ | {"CARGO_ENCODED_RUSTFLAGS": "\x1f".join(flags), "CARGO_TARGET_DIR": str(TARGET)}
    env.pop("RUSTFLAGS", None)
    # Packages of an earlier version would be checked and summed as if they were this one.
    shutil.rmtree(OUT / "bundle", ignore_errors=True)
    cli = ROOT / "node_modules" / "@tauri-apps" / "cli" / "tauri.js"
    subprocess.run(["node", str(cli), "build", *extra, "--", "--locked"], cwd=ROOT, env=env, check=True)


def main(args):
    if args[:1] == ["--check"]:
        return 0 if check(args[1:]) else 1
    build(args)
    program = OUT / ("findmyfile.exe" if os.name == "nt" else "findmyfile")
    packages = [f for f in (OUT / "bundle").glob("*/*") if f.suffix in {".exe", ".deb", ".rpm", ".AppImage", ".dmg"}]
    # The program stores the interface compressed, so its files are checked on their own.
    interface = [f for f in (ROOT / "dist").rglob("*") if f.is_file()]
    # Tauri writes the kind of package in the copy it installs; nothing else may change.
    mark = b"__TAURI_BUNDLE_TYPE_VAR_"
    installed = program.read_bytes().replace(mark + b"UNK", mark + b"NSS")
    if not check([program, *packages, *interface], inside=installed):
        print("\nPrivate data found: do not distribute these files.")
        return 1
    sums = [f"{hashlib.sha256(f.read_bytes()).hexdigest()}  {f.name}" for f in [program, *packages]]
    (OUT / "bundle" / "SHA256SUMS.txt").write_text("\n".join(sums) + "\n", encoding="utf-8")
    print("\n" + "\n".join(sums))
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main(sys.argv[1:]))
