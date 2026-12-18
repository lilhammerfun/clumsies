// A platform hint only highlights a package. Every visitor can choose a different one.
// Apple silicon and Intel Macs can share a user agent. Label the one available
// Mac package explicitly, without querying graphics or device identifiers.
export function desktopPackage({ userAgent, maxTouchPoints }) {
  if (/Android|iPad|iPhone|iPod|CrOS|Mobile|Windows Phone/i.test(userAgent)) return null;
  if (/Macintosh/.test(userAgent)) return maxTouchPoints > 0 ? null : "mac";
  if (/Windows NT/i.test(userAgent)) {
    return !/arm|aarch/i.test(userAgent) && /Win64|WOW64|x64/i.test(userAgent) ? "windows" : null;
  }
  if (/Linux (x86_64|amd64)/i.test(userAgent)) return "linux-x64";
  if (/Linux (aarch64|arm64)/i.test(userAgent)) return "linux-arm";
  return null;
}
