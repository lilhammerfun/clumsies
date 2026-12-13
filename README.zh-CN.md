# Clumsies

[English](README.md) · [使用指南](docs/zh/index.md) · [账号与同步](docs/zh/server.md) · [MIT 许可](LICENSE)

Clumsies 为智能体提供个人记忆。告诉它“以后比较方案先给我表格”，下次向接入的智能体询问选型时，它可以取回这项偏好。在桌面端点开记忆，能看到它来自哪次对话，决定是长期沿用、只限这次，还是撤销。

## 运行开发版

Clumsies 支持 macOS、Windows 和 Linux。[下载桌面应用](https://clumsies.ai/?lang=zh#downloads)后，使用邮箱验证码、Google 或 GitHub 登录。首次登录自动创建独立的个人记忆库。换设备时，请继续使用原登录方式和账号。

在仓库根目录准备 [Tauri 2 的系统依赖](https://v2.tauri.app/start/prerequisites/)、rustup、Bun 1.3.5 和已启动的 Docker Compose v2。Rust 版本由 [rust-toolchain.toml](rust-toolchain.toml) 指定。Linux 构建和运行需有提供 `CXXABI_1.3.15` 的 libstdc++，可用 Debian 13。Windows 使用 MSVC 工具链，运行时需 WebView2 及 [ONNX Runtime](https://onnxruntime.ai/docs/install/) 所需的 [Visual C++ x64 运行库](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist)。

```sh
bun install --frozen-lockfile
bun run dev:server
```

个人服务的运行日志会显示在这个终端。默认仅在回环地址启动 PostgreSQL（55432）和个人服务（8080）。如已设置 `DATABASE_URL`，服务直接使用指定的数据库，请核对环境。可选配置见 [.env.example](.env.example)。

在仓库根目录另开终端，确认返回 `"status":"ok"` 后启动桌面端。

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

输入测试邮箱，点「发送验证码」。默认开发数据库未配置 Resend 时，打开服务终端显示的 `Local development inbox` 链接查看验证码。输入六位数字，点「登录」。正式版使用 Clumsies 云端，开发版默认连接本机。两者的后台服务和登录状态相互独立，开发版数据目录为同级的 `Personal Dev`。

## 开源协议

[MIT](LICENSE) © 2026 Clumsies Lab
