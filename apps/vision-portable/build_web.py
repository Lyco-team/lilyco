#!/usr/bin/env python3
import argparse
import base64
from pathlib import Path
import subprocess
from tempfile import NamedTemporaryFile


APP = Path(__file__).resolve().parent
ROOT = APP.parent.parent


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "target/vision-portable/index.html")
    args = parser.parse_args()
    target = ROOT / "target/vision-portable/wasm"
    subprocess.run(
        [
            "cargo", "build", "--offline", "--locked", "--release",
            "--manifest-path", str(APP / "wasm/Cargo.toml"),
            "--target", "wasm32-unknown-unknown", "--target-dir", str(target),
        ],
        cwd=ROOT,
        check=True,
    )
    wasm = target / "wasm32-unknown-unknown/release/lilyco_vision_wasm.wasm"
    web = APP / "web"
    document = (web / "index.html").read_text()
    replacements = {
        "/* APP_STYLES */": (web / "app.css").read_text(),
        "/* APP_SCRIPT */": (web / "app.js").read_text(),
        "__VISION_WASM__": base64.b64encode(wasm.read_bytes()).decode("ascii"),
    }
    for marker, value in replacements.items():
        document = document.replace(marker, value, 1)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with NamedTemporaryFile(mode="w", encoding="utf-8", dir=args.output.parent, delete=False) as temporary:
        temporary.write(document)
    Path(temporary.name).replace(args.output)
    print(args.output)


if __name__ == "__main__":
    main()
