# Verifying a Clumsies macOS release

Use this procedure for direct downloads from the website and GitHub. The [desktop workflow](../../.github/workflows/release.yml) creates an ad hoc preview on manual runs. A version tag push requires Developer ID signing and creates a draft only after all platform checks pass.

## Rehearse without credentials

Use the repository root on macOS with the [desktop build prerequisites](../../README.md#desktop-development), Python 3.9 or newer and the Apple command line tools. Use a clean checkout without Apple credentials.

```sh
python3 apps/desktop/scripts/macos_release.py check
python3 -m unittest discover -s apps/desktop/scripts -p 'test_macos_release.py' -v
bun install --frozen-lockfile
bun run bundle --no-bundle
CI=true python3 apps/desktop/scripts/macos_release.py preview
python3 apps/desktop/scripts/macos_release.py verify --preview --smoke
```

The last command checks the DMG in `target/release/bundle/dmg`, mounts it read-only and runs the packaged desktop, CLI and daemon in a disposable profile. Expect `Verified ad hoc preview`. Omit `--smoke` to inspect a package without running its code.

## Signing inputs for tagged builds

The [release script](scripts/macos_release.py) sets `APPLE_TEAM_ID` to `59ZR7JA6KJ` and checks the [Tauri identifier](src-tauri/tauri.conf.json) `ai.clumsies.personal`. The signing step receives these GitHub Actions secrets after compilation.

| Secret | Expected input |
| --- | --- |
| `APPLE_CERTIFICATE` | Base64-encoded Developer ID Application PKCS#12 identity |
| `APPLE_CERTIFICATE_PASSWORD` | Password for that identity |
| `APPLE_SIGNING_IDENTITY` | Full signing name matching `Developer ID Application: <name> (59ZR7JA6KJ)` |
| `APPLE_ID` | Apple Account authorized to notarize for this team |
| `APPLE_PASSWORD` | App-specific password for notarization |

[Tauri](https://v2.tauri.app/distribute/sign/macos/) signs the executables, notarizes and staples the app, then signs the disk image. The release script submits the DMG to [Apple's notary service](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow). It staples the DMG only after an accepted submission. If the submission fails or remains pending, use its ID in the signing log to check the result before retrying.

## Verify the download

Run this on the DMG from the draft release. The verifier needs no signing credentials.

```sh
python3 apps/desktop/scripts/macos_release.py verify "/path/to/Clumsies.dmg"
```

Require `Verified Developer ID release` before distribution. This checks the disk image and app with Gatekeeper and validates both stapled tickets. The app, `clumsies` and `clumsiesd` must use the team's Developer ID Application identity, secure timestamps and hardened runtime. Passing a standalone `.app` checks only the application and its contents. If any check fails, keep the draft unpublished and inspect the failed artifact.
