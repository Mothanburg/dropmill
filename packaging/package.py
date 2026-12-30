"""Build a native portable archive from the locked Cargo release artifacts."""
import filecmp
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)


def output(*command):
    return subprocess.check_output(command, text=True, encoding="utf-8")


def inventory(metadata, dest):
    notices = dest / "licenses"
    notices.mkdir()
    lines = ["Package\tVersion\tLicense expression\tSource"]
    for package in sorted(metadata["packages"], key=lambda p: (p["name"], p["version"])):
        if package["id"] in metadata["workspace_members"]:
            continue
        name, version = package["name"], package["version"]
        directory = Path(package["manifest_path"]).parent
        license_id = package["license"] or package["license_file"]
        if not license_id:
            raise RuntimeError(f"Missing license declaration for {name} {version}")
        lines.append(f"{name}\t{version}\t{license_id}\thttps://crates.io/crates/{name}/{version}")
        for file in directory.iterdir():
            if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING")):
                shutil.copyfile(file, notices / f"{name}-{version}-{file.name}")
    (dest / "THIRD-PARTY.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8")


def verify(archive, name, release, version, gui_path, cli_path):
    """Run the actual packaged CLI without needing a desktop or an FFmpeg install."""
    with tempfile.TemporaryDirectory() as tmp:
        if platform.system() == "Darwin":
            subprocess.run(["ditto", "-x", "-k", archive, tmp], check=True)
        else:
            shutil.unpack_archive(archive, tmp)
        root = Path(tmp) / name
        for path in (gui_path, cli_path, Path("LICENSE"), Path("README.md"),
                     Path("docs/release.md"), Path("THIRD-PARTY.tsv")):
            if not (root / path).is_file() or not (root / path).stat().st_size:
                raise RuntimeError(f"Missing or empty file in archive: {path}")
        if not filecmp.cmp(root / cli_path, release / cli_path, shallow=False):
            raise RuntimeError("Packaged CLI differs from the release build")
        actual = output(str(root / cli_path), "--version").strip()
        if actual != f"dropmill {version}":
            raise RuntimeError(f"Unexpected version: {actual}")
        for tool in ("image-to-pdf", "video-concat", "video-compress", "video-to-webp"):
            output(str(root / cli_path), tool, "--help")


def main():
    host = next(line[6:] for line in output("rustc", "-vV").splitlines() if line.startswith("host: "))
    metadata = json.loads(output("cargo", "metadata", "--locked", "--format-version", "1",
                                 "--filter-platform", host))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "dropmill-cli")
    expected = os.environ.get("DROPMILL_BUILD_TARGET", host)
    if host != expected:
        raise RuntimeError(f"Expected {expected}, got {host}")
    if os.environ.get("GITHUB_REF_TYPE") == "tag" and os.environ.get("GITHUB_REF_NAME") != f"v{version}":
        raise RuntimeError(f"Release tag must match Cargo version v{version}")
    release = Path(metadata["target_directory"]) / "release"
    name = f"DropMill-{version}-{host}"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        dest = Path(tmp) / name
        dest.mkdir()
        for filename in ("README.md", "LICENSE"):
            shutil.copy2(ROOT / filename, dest)
        shutil.copytree(ROOT / "docs", dest / "docs")
        inventory(metadata, dest)
        suffix = ".exe" if os.name == "nt" else ""
        shutil.copy2(release / f"dropmill{suffix}", dest)
        gui = dest
        if platform.system() == "Darwin":
            contents = dest / "DropMill.app/Contents"
            gui = contents / "MacOS"
            gui.mkdir(parents=True)
            info = dict(CFBundleExecutable="dropmill-gui", CFBundleIdentifier="app.dropmill.desktop",
                        CFBundleName="DropMill", CFBundlePackageType="APPL",
                        CFBundleShortVersionString=version, CFBundleVersion=version,
                        NSHighResolutionCapable=True, LSMinimumSystemVersion="13.0")
            (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        shutil.copy2(release / f"dropmill-gui{suffix}", gui)
        if platform.system() == "Darwin":
            subprocess.run(["codesign", "--force", "--sign", "-", dest / "DropMill.app"], check=True)
            subprocess.run(["ditto", "-c", "-k", "--keepParent", dest, dist / f"{name}.zip"], check=True)
        else:
            shutil.make_archive(str(dist / name), "zip" if suffix else "gztar", tmp, name)
        extension = "zip" if suffix or platform.system() == "Darwin" else "tar.gz"
        verify(dist / f"{name}.{extension}", name, release, version,
               gui.relative_to(dest) / f"dropmill-gui{suffix}", Path(f"dropmill{suffix}"))
    print(f"Verified {name} under {dist}")


if __name__ == "__main__":
    main()
