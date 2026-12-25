"""Exercise release gates with synthetic credentials and no Apple requests."""

import json
import os
from pathlib import Path
import plistlib
import subprocess
import unittest
from unittest.mock import patch

import macos_release as release


class SigningTests(unittest.TestCase):
    def setUp(self):
        self.env = {
            "APPLE_SIGNING_IDENTITY": f"Developer ID Application: Example ({release.TEAM_ID})",
            "APPLE_ID": "example@localhost.invalid",
            "APPLE_PASSWORD": "dummy-password",
            "APPLE_CERTIFICATE": "dummy-certificate",
            "APPLE_CERTIFICATE_PASSWORD": "dummy-passphrase",
        }

    def test_identity_is_pinned_to_the_personal_team(self):
        self.assertEqual(release.signing_environment(self.env)["APPLE_TEAM_ID"], "59ZR7JA6KJ")
        for identity in ("-", "Developer ID Application", "Apple Distribution: Example (59ZR7JA6KJ)",
                         "Developer ID Application: Example (OTHER12345)"):
            with self.subTest(identity=identity), self.assertRaisesRegex(ValueError, "APPLE_SIGNING_IDENTITY"):
                release.signing_environment({**self.env, "APPLE_SIGNING_IDENTITY": identity})
        with self.assertRaisesRegex(ValueError, "APPLE_TEAM_ID"):
            release.signing_environment({**self.env, "APPLE_TEAM_ID": "OTHER12345"})

    @patch("macos_release.subprocess.run")
    def test_missing_credentials_never_fall_back_to_preview(self, run):
        for key in self.env:
            with self.subTest(key=key), patch.dict(os.environ, {**self.env, key: ""}, clear=True):
                with self.assertRaisesRegex(ValueError, key):
                    release.package(preview=False)
        run.assert_not_called()

    @patch("macos_release.subprocess.run")
    def test_preview_cannot_submit_or_inherit_credentials(self, run):
        with patch.dict(os.environ, self.env, clear=True):
            release.package(preview=True)
        run.assert_called_once()
        self.assertEqual(run.call_args.kwargs["env"], {"APPLE_SIGNING_IDENTITY": "-"})

    @patch("builtins.print")
    @patch("macos_release.check_signature")
    @patch("macos_release.subprocess.run")
    def test_only_accepted_images_are_stapled(self, run, signature, log):
        image = Path("Clumsies.dmg")
        for status, code in (("Invalid", 0), ("In Progress", 0), ("Accepted", 1), ("Accepted", 0)):
            with self.subTest(status=status, code=code):
                run.reset_mock()
                run.return_value = subprocess.CompletedProcess([], code, json.dumps({"status": status, "id": "test"}))
                if status == "Accepted" and not code:
                    release.notarize_image(image, self.env)
                    run.assert_called_with(["xcrun", "stapler", "staple", image], check=True)
                else:
                    with self.assertRaises(ValueError) as failure:
                        release.notarize_image(image, self.env)
                    self.assertNotIn(self.env["APPLE_PASSWORD"], str(failure.exception))
                    run.assert_called_once()
                signature.assert_called_with(image, preview=False)
                self.assertNotIn(self.env["APPLE_PASSWORD"], str(log.call_args_list))


class VerificationTests(unittest.TestCase):
    info = plistlib.dumps({
        "CFBundleIdentifier": release.BUNDLE_ID,
        "CFBundleExecutable": "clumsies-desktop",
        "CFBundleShortVersionString": "1.2.3",
    })

    @patch("macos_release.subprocess.run")
    @patch("macos_release.check_signature")
    def test_release_assesses_both_the_disk_image_and_the_enclosed_app(self, signature, run):
        image = Path("Clumsies.dmg")
        event = {"GITHUB_EVENT_NAME": "push", "GITHUB_REF_TYPE": "tag", "GITHUB_REF_NAME": "v1.2.3"}
        with patch.dict(os.environ, event), patch.object(Path, "read_bytes", return_value=self.info):
            release.verify_image(image, preview=False, smoke=False)
        commands = [call.args[0] for call in run.call_args_list]
        mount = next(cmd[-2] for cmd in commands if cmd[:2] == ["hdiutil", "attach"])
        self.assertFalse(mount.exists())
        app = mount / "Clumsies.app"
        for item in (image, app):
            self.assertIn(["xcrun", "stapler", "validate", item], commands)
        self.assertEqual([(cmd[3], cmd[-1]) for cmd in commands if cmd[0] == "spctl"],
                         [("open", image), ("execute", app)])
        self.assertEqual(signature.call_count, 4)

    @patch("macos_release.subprocess.run")
    def test_wrong_bundle_or_release_tag_stops_before_execution(self, run):
        event = {"GITHUB_EVENT_NAME": "push", "GITHUB_REF_TYPE": "tag", "GITHUB_REF_NAME": "v1.2.4"}
        with patch.dict(os.environ, event):
            for data, reason in [(plistlib.dumps({}), "Unexpected application"), (self.info, "release tag")]:
                with patch.object(Path, "read_bytes", return_value=data), self.assertRaisesRegex(ValueError, reason):
                    release.verify_app(Path("Clumsies.app"), preview=False, smoke=True)
        run.assert_not_called()

    @patch("macos_release.subprocess.run")
    def test_release_requires_team_runtime_and_timestamp(self, run):
        helper = Path("clumsiesd")
        for details, reason in (("Timestamp=example", "runtime"),
                                ("CodeDirectory flags=0x10000(runtime)", "timestamp")):
            with self.subTest(reason=reason):
                run.reset_mock()
                run.return_value = subprocess.CompletedProcess([], 0, stderr=details)
                with self.assertRaisesRegex(ValueError, reason):
                    release.check_signature(helper, preview=False)
                self.assertIn(f"-R={release.REQUIREMENT}", run.call_args_list[0].args[0])

    @patch("macos_release.subprocess.run")
    def test_invalid_sidecar_stops_before_execution_and_ejects_image(self, run):
        def simulate(args, **kwargs):
            details = f"Identifier={release.BUNDLE_ID}\nCodeDirectory flags=0x10000(runtime)\nTimestamp=example"
            return subprocess.CompletedProcess(args, int(args[-1].name == "clumsiesd"), stderr=details)

        run.side_effect = simulate
        with patch.object(Path, "read_bytes", return_value=self.info), patch.dict(os.environ, {}, clear=True):
            with self.assertRaisesRegex(ValueError, "clumsiesd"):
                release.verify_image(Path("Clumsies.dmg"), preview=False, smoke=True)
        commands = [call.args[0] for call in run.call_args_list]
        self.assertEqual(commands[-1][:2], ["hdiutil", "detach"])
        self.assertEqual([cmd[-1].name for cmd in commands if cmd[:2] == ["codesign", "--verify"]],
                         ["Clumsies.dmg", "Clumsies.app", "clumsies", "clumsiesd"])
        self.assertFalse(any("verify-personal.py" in str(cmd) for cmd in commands))


if __name__ == "__main__":
    unittest.main()
