"""Build a slim, self-contained portable release archive from locked Cargo release artifacts."""

import filecmp
import hashlib
import json
import os
import platform
import plistlib
import shutil
import subprocess
import tempfile
from collections import deque
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
os.chdir(ROOT)


def output(*command):
    return subprocess.check_output(command, text=True, encoding="utf-8")


def runtime_packages(metadata):
    """Collect non-workspace runtime dependencies reachable from dropmill binaries."""
    packages_by_id = {pkg["id"]: pkg for pkg in metadata["packages"]}
    workspace_ids = set(metadata["workspace_members"])
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}

    roots = [
        pkg["id"]
        for pkg in metadata["packages"]
        if pkg["id"] in workspace_ids and pkg["name"] in ("dropmill-cli", "dropmill-gui")
    ]
    visited = set(roots)
    queue = deque(roots)
    while queue:
        current = queue.popleft()
        node = nodes.get(current)
        if not node:
            continue
        for dep in node.get("deps", []):
            dep_kinds = dep.get("dep_kinds", [])
            # Keep normal runtime dependencies (kind is None); exclude dev-only and build-only deps.
            if dep_kinds and not any(dk.get("kind") is None for dk in dep_kinds):
                continue
            dep_id = dep["pkg"]
            if dep_id not in visited:
                visited.add(dep_id)
                queue.append(dep_id)

    return sorted(
        (packages_by_id[pid] for pid in visited if pid not in workspace_ids and pid in packages_by_id),
        key=lambda p: (p["name"], p["version"]),
    )


def write_third_party_notices(metadata, dest):
    """Write a single consolidated, deduplicated THIRD-PARTY-NOTICES.txt file."""
    pkgs = runtime_packages(metadata)
    table_lines = [
        "DropMill Third-Party Software Notices",
        "=====================================",
        "",
        "DropMill is licensed under GPL-3.0-or-later (see LICENSE).",
        "The following third-party Rust crates are linked into the distributed binaries:",
        "",
        f"{'Package':<36} {'Version':<16} {'License':<36} Source",
        "-" * 116,
    ]

    unique_texts = {}
    for pkg in pkgs:
        name, version = pkg["name"], pkg["version"]
        license_id = pkg.get("license") or pkg.get("license_file")
        if not license_id:
            raise RuntimeError(f"Missing license declaration for {name} {version}")
        source = f"https://crates.io/crates/{name}/{version}"
        table_lines.append(f"{name:<36} {version:<16} {license_id:<36} {source}")

        pkg_dir = Path(pkg["manifest_path"]).parent
        for entry in sorted(pkg_dir.iterdir(), key=lambda p: p.name):
            if not entry.is_file():
                continue
            upper = entry.name.upper()
            if upper.startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING")):
                try:
                    raw = entry.read_text(encoding="utf-8", errors="replace").strip()
                except OSError:
                    continue
                if not raw:
                    continue
                normalized = "\n".join(line.rstrip() for line in raw.splitlines())
                digest = hashlib.sha256(normalized.encode("utf-8")).hexdigest()
                if digest not in unique_texts:
                    unique_texts[digest] = (entry.name, normalized, [])
                unique_texts[digest][2].append(f"{name} {version}")

    sections = ["\n".join(table_lines), "", "Deduplicated License & Notice Texts", "==================================="]
    for filename, text, crates in sorted(unique_texts.values(), key=lambda item: (-len(item[2]), item[0])):
        header = f"--- {filename} ({len(crates)} crate(s): {', '.join(crates[:12])}"
        if len(crates) > 12:
            header += f", ... +{len(crates) - 12} more"
        header += ") ---"
        sections.append(f"\n{header}\n\n{text}\n")

    (dest / "THIRD-PARTY-NOTICES.txt").write_text("\n".join(sections), encoding="utf-8")


def verify(archive, name, release, version, gui_path, cli_path):
    """Unpack and smoke-test the packaged CLI without requiring a display or FFmpeg."""
    with tempfile.TemporaryDirectory() as tmp:
        if platform.system() == "Darwin":
            subprocess.run(["ditto", "-x", "-k", str(archive), tmp], check=True)
        else:
            shutil.unpack_archive(str(archive), tmp)
        root = Path(tmp) / name
        for path in (
            gui_path,
            cli_path,
            Path("LICENSE"),
            Path("README.md"),
            Path("README_zh.md"),
            Path("THIRD-PARTY-NOTICES.txt"),
        ):
            target = root / path
            if not target.is_file() or not target.stat().st_size:
                raise RuntimeError(f"Missing or empty file in archive: {path}")
        if not filecmp.cmp(root / cli_path, release / cli_path, shallow=False):
            raise RuntimeError("Packaged CLI differs from the release build")
        actual = output(str(root / cli_path), "--version").strip()
        if actual != f"dropmill {version}":
            raise RuntimeError(f"Unexpected version: {actual}")
        for tool in ("image-to-pdf", "video-concat", "video-compress", "video-to-webp"):
            output(str(root / cli_path), tool, "--help")


def main():
    host = next(
        line[6:] for line in output("rustc", "-vV").splitlines() if line.startswith("host: ")
    )
    metadata = json.loads(
        output(
            "cargo",
            "metadata",
            "--locked",
            "--format-version",
            "1",
            "--filter-platform",
            host,
        )
    )
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "dropmill-cli")
    expected = os.environ.get("DROPMILL_BUILD_TARGET", host)
    if host != expected:
        raise RuntimeError(f"Expected {expected}, got {host}")
    if (
        os.environ.get("GITHUB_REF_TYPE") == "tag"
        and os.environ.get("GITHUB_REF_NAME") != f"v{version}"
    ):
        raise RuntimeError(f"Release tag must match Cargo version v{version}")

    release = Path(metadata["target_directory"]) / "release"
    name = f"DropMill-{version}-{host}"
    dist = ROOT / "dist"
    dist.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        dest = Path(tmp) / name
        dest.mkdir()
        for filename in ("README.md", "README_zh.md", "LICENSE"):
            shutil.copy2(ROOT / filename, dest)
        write_third_party_notices(metadata, dest)

        suffix = ".exe" if os.name == "nt" else ""
        shutil.copy2(release / f"dropmill{suffix}", dest)
        gui_dir = dest
        if platform.system() == "Darwin":
            contents = dest / "DropMill.app/Contents"
            gui_dir = contents / "MacOS"
            gui_dir.mkdir(parents=True)
            info = dict(
                CFBundleExecutable="dropmill-gui",
                CFBundleIdentifier="app.dropmill.desktop",
                CFBundleName="DropMill",
                CFBundlePackageType="APPL",
                CFBundleShortVersionString=version,
                CFBundleVersion=version,
                NSHighResolutionCapable=True,
                LSMinimumSystemVersion="13.0",
            )
            (contents / "Info.plist").write_bytes(plistlib.dumps(info))
        shutil.copy2(release / f"dropmill-gui{suffix}", gui_dir)

        if platform.system() == "Darwin":
            subprocess.run(
                ["codesign", "--force", "--sign", "-", str(dest / "DropMill.app")],
                check=True,
            )
            archive = dist / f"{name}.zip"
            subprocess.run(
                ["ditto", "-c", "-k", "--keepParent", str(dest), str(archive)],
                check=True,
            )
        else:
            archive_fmt = "zip" if suffix else "gztar"
            shutil.make_archive(str(dist / name), archive_fmt, tmp, name)
            ext = "zip" if suffix else "tar.gz"
            archive = dist / f"{name}.{ext}"

        verify(
            archive,
            name,
            release,
            version,
            gui_dir.relative_to(dest) / f"dropmill-gui{suffix}",
            Path(f"dropmill{suffix}"),
        )
    print(f"Verified slim archive {archive.name} under {dist}")


if __name__ == "__main__":
    main()
