"""Download CPython and install the two engine projects and server requirements."""
import argparse
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import urllib.request


ROOT = Path(__file__).resolve().parents[1]
PYTHON_RELEASE = "20261026"
PYTHON_VERSION = "3.12.16"
PYTHON_SHA256 = {
    "aarch64-apple-darwin": "fbf4afef53c2a6b72bb741bc06d5671a9dfaf87bd84e5aa73ac9b3d0d589f14e",
    "x86_64-pc-windows-msvc": "590dfcbe3a34c07301e6332e13e2188b98655cd072b08afa45a7998dc4c22bc5",
    "x86_64-unknown-linux-gnu": "6a79e922e50006b601f29e688407659da1c2b86ebcd4e9c7254cf234be8b89de",
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("target", choices=PYTHON_SHA256)
    parser.add_argument("output", type=Path, help="directory that will contain python/")
    parser.add_argument("roadrunner", type=Path)
    parser.add_argument("tellurium", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    python_dir = output / "python"
    if python_dir.exists():
        parser.error(f"{python_dir} already exists")
    output.mkdir(parents=True, exist_ok=True)
    mac = args.target == "aarch64-apple-darwin"
    windows = args.target == "x86_64-pc-windows-msvc"
    url = (
        f"https://github.com/astral-sh/python-build-standalone/releases/download/{PYTHON_RELEASE}/"
        f"cpython-{PYTHON_VERSION}+{PYTHON_RELEASE}-{args.target}-install_only.tar.gz"
    )
    python = python_dir / ("python.exe" if windows else "bin/python3")
    env = {**os.environ, "PYTHONUTF8": "1"}
    if mac:
        env["MACOSX_DEPLOYMENT_TARGET"] = "14.0"

    def pip(*options):
        subprocess.run([python, "-Es", "-m", "pip", *options], env=env, check=True)

    with tempfile.TemporaryDirectory(prefix="hwacha-release-") as temp:
        temp = Path(temp)
        archive = temp / "python.tar.gz"
        print(f"Downloading {url}", flush=True)
        with urllib.request.urlopen(url, timeout=120) as source, archive.open("wb") as destination:
            shutil.copyfileobj(source, destination)
        with archive.open("rb") as downloaded:
            if hashlib.file_digest(downloaded, "sha256").hexdigest() != PYTHON_SHA256[args.target]:
                raise SystemExit(f"SHA-256 mismatch for {url}")
        shutil.unpack_archive(archive, output, filter="data")
        engine, tellurium = args.roadrunner.resolve(), args.tellurium.resolve()
        # tellurium-nitro still asks for `libroadrunner_nitro`, but the engine now ships as `roadrunner-nitro`.
        # Install its other requirements ourselves, then tellurium-nitro itself with --no-deps.
        tn_requirements = temp / "tellurium-requirements.txt"
        tn_requirements.write_text("".join(
            line for line in (tellurium / "requirements.txt").read_text().splitlines(keepends=True)
            if not line.strip().lower().replace("-", "_").startswith("libroadrunner_nitro")))
        requirements = ("-r", tn_requirements, "-r", ROOT / "server" / "requirements.txt")
        if mac:
            local = temp / "projects"
            wheelhouse = temp / "wheels"
            pip("wheel", "--no-deps", "--wheel-dir", local, engine, tellurium)
            engine_wheels = [w for w in local.glob("*.whl") if not w.name.lower().startswith("tellurium")]
            tellurium_wheels = [w for w in local.glob("*.whl") if w.name.lower().startswith("tellurium")]
            # A newer runner would otherwise select wheels built for newer macOS releases.
            pip("download", "--platform", "macosx_14_0_arm64", "--only-binary=:all:",
                "--dest", wheelhouse, *engine_wheels, *requirements)
            pip("install", "--no-index", "--find-links", wheelhouse, *sorted(wheelhouse.glob("*.whl")))
            pip("install", "--no-deps", *tellurium_wheels)
        else:
            pip("install", engine, *requirements)
            pip("install", "--no-deps", tellurium)

    pip("uninstall", "-y", "libroadrunner")
    subprocess.run(
        [python, "-Es", "-c", "import importlib.util as u, tellurium_nitro as te; "
         "assert u.find_spec('roadrunner') is None; print(te.turbo())"],
        env=env, check=True,
    )


if __name__ == "__main__":
    main()
