import assert from "node:assert/strict";
import { desktopPackage } from "../site/assets/platform.js";

const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15";
for (const [userAgent, maxTouchPoints, expected] of [
  [mac, 0, "mac"],
  [mac, 1, null], // Tablet requesting the desktop site
  [mac + " Mobile/15E148", 0, null],
  ["Mozilla/5.0 (Windows NT 10.0; Win64; x64)", 1, "windows"],
  ["Mozilla/5.0 (Windows NT 10.0; Win64; ARM64)", 2, null],
  ["Mozilla/5.0 (Windows NT 6.1; Win32)", 0, null],
  ["Mozilla/5.0 (X11; Linux x86_64)", 0, "linux-x64"],
  ["Mozilla/5.0 (X11; Linux aarch64; rv:145.0)", 0, "linux-arm"],
  ["Mozilla/5.0 (Linux aarch64; Android 15)", 5, null],
  ["Mozilla/5.0 (X11; CrOS x86_64)", 0, null],
  ["Mozilla/5.0 (X11; Linux i686)", 0, null],
  ["", 0, null],
]) {
  assert.equal(desktopPackage({ userAgent, maxTouchPoints }), expected, userAgent);
}
console.log("Desktop installer suggestions and the manual platform chooser passed.");
