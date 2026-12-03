"""Verify that the packaged frontends contain the release's exact offline page."""

from pathlib import Path
import sys
from tarfile import open as open_tar
from zipfile import ZipFile


def main() -> None:
    root = Path(sys.argv[1])
    page = (root / "lilyco-vision-web.html").read_bytes()
    for name, member in (
        ("lilyco-vision-windows-x86_64.zip", "index.html"),
        ("lilyco-vision-android-debug.apk", "assets/index.html"),
        ("lilyco-vision-harmony-unsigned.hap", "resources/rawfile/index.html"),
    ):
        archive = root / name
        if archive.exists() or archive.suffix != ".hap":
            with ZipFile(archive) as package:
                if package.read(member) != page:
                    raise SystemExit(f"{name}: offline page bytes differ")
    with open_tar(root / "lilyco-vision-linux-x86_64.tar.gz") as package:
        with package.extractfile("index.html") as member:
            if member.read() != page:
                raise SystemExit("Linux package: offline page bytes differ")
    print("Packaged offline pages match.")


if __name__ == "__main__":
    main()
