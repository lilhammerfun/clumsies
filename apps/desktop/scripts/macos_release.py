"""Package the existing Tauri build and verify the macOS download."""

import argparse
import json
import os
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import sys
import tempfile


DESKTOP = Path(__file__).resolve().parents[1]
ROOT = DESKTOP.parents[1]
TEAM_ID = "59ZR7JA6KJ"
BUNDLE_ID = "ai.clumsies.personal"
SIDECARS = ("clumsies", "clumsiesd")
# Apple TN3127: Developer ID intermediate and Developer ID Application leaf.
REQUIREMENT = (
    "anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists "
    "and certificate leaf[field.1.2.840.113635.100.6.1.13] exists "
    f'and certificate leaf[subject.OU] = "{TEAM_ID}"'
)


def check_project():
    tauri = DESKTOP / "src-tauri"
    config = json.loads((tauri / "tauri.conf.json").read_text())
    bundle = json.loads((tauri / "bundle.json").read_text())["bundle"]
    if config["identifier"] != BUNDLE_ID or not config["bundle"]["macOS"]["hardenedRuntime"]:
        raise ValueError("Check the Clumsies bundle identifier and hardened runtime setting")
    if sorted(bundle["externalBin"]) != [f"binaries/{name}" for name in SIDECARS]:
        raise ValueError("Review signing checks for the configured Tauri sidecars")
    for tool in ("codesign", "hdiutil", "spctl"):
        if not shutil.which(tool):
            raise ValueError(f"Missing macOS tool: {tool}")
    for tool in ("notarytool", "stapler"):
        subprocess.run(["xcrun", "--find", tool], check=True)
    print(f"Release policy for Clumsies {config['version']} ({BUNDLE_ID}) requires "
          f"Developer ID Application ({TEAM_ID})", flush=True)


def signing_environment(env):
    for key in ("APPLE_SIGNING_IDENTITY", "APPLE_ID", "APPLE_PASSWORD",
                "APPLE_CERTIFICATE", "APPLE_CERTIFICATE_PASSWORD"):
        if not env.get(key, "").strip():
            raise ValueError(f"Missing {key}")
    if env.get("APPLE_TEAM_ID", TEAM_ID) != TEAM_ID:
        raise ValueError("Unexpected APPLE_TEAM_ID")
    if not re.fullmatch(rf"Developer ID Application: .+ \({TEAM_ID}\)", env["APPLE_SIGNING_IDENTITY"]):
        raise ValueError(f"APPLE_SIGNING_IDENTITY must be the full Developer ID Application name for {TEAM_ID}")
    return {**env, "APPLE_TEAM_ID": TEAM_ID}


def disk_image():
    images = list((ROOT / "target/release/bundle/dmg").glob("*.dmg"))
    if len(images) != 1:
        raise ValueError(f"Expected one release DMG, found {len(images)}")
    return images[0]


def check_signature(path, preview):
    args = ["codesign", "--verify", "--strict"]
    if path.suffix == ".app":
        args.append("--deep")
    if not preview:
        args.append(f"-R={REQUIREMENT}")
    if subprocess.run([*args, path]).returncode:
        expected = "an intact signature" if preview else f"Developer ID Application ({TEAM_ID})"
        raise ValueError(f"{path.name}: expected {expected}")
    details = subprocess.run(["codesign", "--display", "--verbose=4", path],
                             text=True, capture_output=True, check=True).stderr
    if path.suffix == ".app" and f"Identifier={BUNDLE_ID}" not in details.splitlines():
        raise ValueError(f"Wrong signing identifier: {path}")
    if path.suffix != ".dmg" and not re.search(r"^CodeDirectory .*flags=.*\bruntime\b", details, re.M):
        raise ValueError(f"Missing hardened runtime: {path}")
    if preview:
        if "Signature=adhoc" not in details.splitlines():
            raise ValueError(f"Expected an ad hoc preview signature: {path}")
    elif not re.search(r"^Timestamp=.+", details, re.M):
        raise ValueError(f"Missing secure timestamp: {path}")


def notarize_image(image, env):
    # Tauri already notarized and stapled the .app before signing the DMG.
    check_signature(image, preview=False)
    result = subprocess.run([
        "xcrun", "notarytool", "submit", image, "--wait", "--output-format", "json",
        "--apple-id", env["APPLE_ID"], "--password", env["APPLE_PASSWORD"], "--team-id", TEAM_ID,
    ], stdout=subprocess.PIPE)
    # CalledProcessError would include the password in the command line.
    receipt = json.loads(result.stdout or b"{}")
    if receipt.get("id"):
        print(f"DMG submission {receipt['id']}: {receipt.get('status', 'unknown')}", flush=True)
    if result.returncode or receipt.get("status") != "Accepted":
        raise ValueError(f"DMG notarization was not confirmed (notarytool exit {result.returncode})")
    subprocess.run(["xcrun", "stapler", "staple", image], check=True)


def package(preview):
    if preview:
        env = {k: v for k, v in os.environ.items() if not k.startswith("APPLE_")}
        env["APPLE_SIGNING_IDENTITY"] = "-"
    else:
        env = signing_environment(os.environ)
    subprocess.run(["bun", "run", "tauri", "bundle", "--bundles", "dmg",
                    "--config", "src-tauri/bundle.json"], cwd=DESKTOP, env=env, check=True)
    if not preview:
        notarize_image(disk_image(), env)


def verify_app(app, preview, smoke):
    info = plistlib.loads((app / "Contents/Info.plist").read_bytes())
    if info.get("CFBundleIdentifier") != BUNDLE_ID or info.get("CFBundleExecutable") != "clumsies-desktop":
        raise ValueError(f"Unexpected application: {app}")
    if os.environ.get("GITHUB_EVENT_NAME") == "push" and os.environ.get("GITHUB_REF_TYPE") == "tag":
        if f"v{info.get('CFBundleShortVersionString')}" != os.environ.get("GITHUB_REF_NAME"):
            raise ValueError("The disk image contains a different version from the release tag")
    check_signature(app, preview)
    binaries = app / "Contents/MacOS"
    for name in SIDECARS:
        check_signature(binaries / name, preview)
    if not preview:
        subprocess.run(["xcrun", "stapler", "validate", app], check=True)
        subprocess.run(["spctl", "--assess", "--type", "execute", "-vv", app], check=True)
    if smoke:
        subprocess.run([sys.executable, ROOT / "dev/verify-personal.py", "--offline",
                        "--window", "--bin-dir", binaries], check=True)


def verify_image(image, preview, smoke):
    subprocess.run(["hdiutil", "verify", image], check=True)
    if not preview:
        check_signature(image, preview=False)
        subprocess.run(["xcrun", "stapler", "validate", image], check=True)
        subprocess.run(["spctl", "--assess", "--type", "open", "--context",
                        "context:primary-signature", "-vv", image], check=True)
    mount = Path(tempfile.mkdtemp(prefix="clumsies-image-"))
    try:
        subprocess.run(["hdiutil", "attach", "-nobrowse", "-readonly",
                        "-mountpoint", mount, image], check=True)
        try:
            verify_app(mount / "Clumsies.app", preview, smoke)
        finally:
            subprocess.run(["hdiutil", "detach", mount], check=True)
    finally:
        if mount.exists():
            mount.rmdir()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("check", help="Check the project and local tools without credentials")
    commands.add_parser("preview", help="Bundle a prebuilt app with ad hoc signatures")
    commands.add_parser("sign", help="Sign the prebuilt app and submit the app and DMG to Apple")
    verify = commands.add_parser("verify", help="Verify a release DMG or app without signing credentials")
    verify.add_argument("path", type=Path, nargs="?", help="Defaults to the release DMG")
    verify.add_argument("--preview", action="store_true", help="Require ad hoc signatures instead")
    verify.add_argument("--smoke", action="store_true", help="Run the enclosed app in a disposable profile")
    args = parser.parse_args()
    if args.command == "check":
        check_project()
    elif args.command == "verify":
        path = (args.path or disk_image()).resolve()
        if path.suffix == ".app":
            verify_app(path, args.preview, args.smoke)
        elif path.suffix == ".dmg":
            verify_image(path, args.preview, args.smoke)
        else:
            parser.error("Expected a .dmg or .app")
        print(f"Verified {'ad hoc preview' if args.preview else 'Developer ID release'}: {path}")
    else:
        check_project()
        package(preview=args.command == "preview")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
