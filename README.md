# Clumsies

[简体中文](README.zh-CN.md) · [User guide](docs/index.md) · [Account and sync](docs/server.md) · [MIT license](LICENSE)

Clumsies gives your agents a personal memory. Tell an agent you prefer a table when comparing options. On a later request, a connected agent can recall that preference. Open the desktop app to see the conversation behind it, correct the interpretation or retire the rule.

## Run from source

The desktop app runs on macOS, Windows and Linux. [Download Clumsies](https://clumsies.ai/?lang=en#downloads), then sign in with an email code, Google or GitHub. First sign-in creates your personal library. Use the same method and account on every device.

Install [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/), rustup, Bun 1.3.5 and Docker with Compose v2. The repository [pins the Rust toolchain](rust-toolchain.toml). Use MSVC on Windows. Windows runtime dependencies include WebView2 and the [Visual C++ x64 runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) for [ONNX Runtime](https://onnxruntime.ai/docs/install/). Linux needs libstdc++ with `CXXABI_1.3.15` for the bundled inference runtime. Debian 13 works.

Run these commands from the repository root.

```sh
bun install --frozen-lockfile
bun run dev:server
```

The terminal shows server logs. By default, development PostgreSQL (55432) and the cloud API (8080) listen on loopback. If `DATABASE_URL` is set, the server uses that database directly. Review [.env.example](.env.example) before changing the defaults.

In another terminal at the same root, check for `"status":"ok"` and start the desktop app.

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

Enter a test address and choose **发送验证码**. When using the default development database without Resend, open the **Local development inbox** link printed in the API terminal and enter the six-digit code. Release builds use the hosted service. Debug builds use loopback and a separate `Personal Dev` directory for the daemon, credentials and local libraries.

## License

[MIT](LICENSE) © 2026 Clumsies Lab
