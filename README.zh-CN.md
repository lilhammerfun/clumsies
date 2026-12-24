# Clumsies

> [!WARNING]
> **请勿使用当前版本。** 0.21 系列仍在重写中。请勿安装、连接日常使用的智能体、导入真实对话或用它打开旧版数据。
>
> 请保留旧版数据的独立备份。新版没有提供从团队库到个人库的自动迁移流程。旧版行为请查阅 [0.20.9 文档快照](https://github.com/lilhammerfun/clumsies/tree/v0.20.9/docs/zh)。

[English](README.md) · [使用指南](docs/zh/index.md) · [账号与同步](docs/zh/server.md) · [MIT 许可](LICENSE)

## 为什么 0.21 是一次方向变更

0.20 解决的是团队如何共同维护一份规范。可在日常工作中，很多值得记住的信息只出现在一句对话里。换个会话或智能体，你就得再解释一遍。

因此，0.21 把重心转向个人记忆。主分支移除了团队 Markdown 规范库、草稿评审和发布流程。新版为每个账号建立个人记忆库，从获准读取的对话中提取事实、偏好和指令，记录它们的来源、适用项目和有效时间。

例如，你在项目 A 的对话里说「项目 B 的测试用 SQLite」。智能体在 B 中回答测试配置问题时可以找回这条事实。你可以沿图谱回到 A 中的原话，检查「测试」这个条件有没有丢失，也可以更正或撤销记忆。

Clumsies 以 MIT 许可免费开源。提取记忆可以使用本地模型，也可以连接外部模型。外部服务可能收到对话内容并收取费用。

[查看记忆图谱](docs/public/space.png) · [跨项目召回](docs/zh/guides/projects.md) · [记忆强度与遗忘](docs/zh/technical/retention.md)

## 仅供开发者隔离测试

以下步骤只适用于独立开发环境。请使用测试账号和虚构数据。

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

1. 输入测试邮箱，点「发送验证码」。默认开发数据库未配置 Resend 时，打开服务终端显示的 `Local development inbox` 链接查看验证码。输入六位数字，点「登录」。正式版使用 Clumsies 云端，开发版默认连接本机。两者的后台服务和登录状态相互独立，开发版数据目录为同级的 `Personal Dev`。
2. 在「设置记忆空间」选择 Codex 或 Claude Code，核对要修改的文件后允许接入。若应用提示授权，先核对本机 `clumsies hook` 的路径。
3. 点「连接模型」，选择服务商并测试。测试只发送虚构示例。通过后选择「仅处理新消息」，或确认要处理的已有对话。以后可在「设置 → 语言模型」更改。详见[接入指南](docs/zh/guides/agent-runtime.md)。
4. 明确说出一项偏好。在顶部搜索框中找到它，核对适用条件，展开来源查看原话。「设置 → 检索与保留」控制检索时间上限。

[第一条记忆](docs/zh/quickstart/index.md)包含无需修改 Codex 或 Claude Code 配置的命令行示例。接入会写入本机配置，关闭窗口后后台服务仍可响应。默认同步记忆与经历摘要，摘要可含原话片段。对话原文默认只保留在本机。请先阅读[记忆权限、自动清理与删除](docs/zh/guides/memory.md)。

## 在浏览器中检查桌面界面

安装依赖并启动 Docker 后，在仓库根目录运行 `bun run preview:desktop`。预览使用 Python 3、Rust 和 Node.js（20.19 及以上的 20.x 版本或 22.12+），无需另开开发服务器。

运行 `bun run preview:desktop --setup --port 1422` 可在[浏览器](http://127.0.0.1:1422/)查看已接入 Codex、尚未连接模型的示例库。输入密钥和测试连接仅限桌面端。

打开[本机预览](http://127.0.0.1:1421/)，搜索 Clumsies 并选择该项目。在详情面板中，点击 HawDB 可切换到这个节点。点击「数据库」可展开相关记忆，再点击记忆内容即可查看来源。

预览使用临时账号和示例库，按 Ctrl+C 停止后清除。节点和连线使用 SVG，方便逐项批注。[切换到桌面端的 Canvas 渲染](http://127.0.0.1:1421/?renderer=canvas)可比对绘制效果。登录、同步、接入和文件导入请用桌面端验证。

## 检查与打包

```sh
bun run check && bun run test && bun run build
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace -- --test-threads=1
bun run verify:memory
python3 dev/verify-personal.py
bun run build:docs && bun dev/check-docs-search.mjs && python3 dev/check-doc-assets.py
```

Rust 测试按真实时间执行首轮 40 ms 检索，串行运行可减少同时读写多个库造成的干扰。

`bun run verify:memory` 使用优化构建，在隔离的本机库中分别实时接入和导入[同一组合成会话](crates/clumsiesd/src/personal/tests/quality.json)。检查身份、关系、来源、更正和补查，输出各项分母及失败样本编号。无需登录、Docker 或模型密钥。

按[服务配置](docs/zh/guides/agent-runtime.md)设置 SystemOne 接口、模型和凭据。使用[自建 CPU 服务](deploy/systemone/README.md)时设置 `CLUMSIES_SYSTEMONE_MODE=background`。以下命令只发送合成数据，不读取日常个人库。使用付费接口会产生相应费用。

- `bun run verify:systemone` 检查 8 条反馈，报告耗时、误判、漏补查、误补查和意外分数。
- `bun run verify:systemone:full` 增加三组共 116 条反馈和 16 条同名指代判断。在后台模式下还验证结果写入和重放。
- `bun run verify:personal --release --systemone` 用临时账号验证两段合成对话。明确指出遗漏时当轮补查，仅在后台识别出遗漏时维持当轮额度。两种情况都检查重放，结束时撤权。需要 Docker 和后台模式。

`python3 dev/verify-personal.py` 使用临时目录和独立 PostgreSQL，检查注册、接入、同名拆分与合并、历史查询、负反馈、跨设备同步、原件丢弃和账号隔离。`--oidc` 额外启动临时身份服务，验证浏览器登录与再次登录。`--offline` 仅检查未登录、重启和 MCP 协议。

运行 `python3 dev/verify-personal.py --measure-recall` 可额外在独立临时账号写入 124 条知识，分别按当前项目、指定事实、两步关系和跨项目举例查询，每组 30 次。每组应返回 30/30，误用其他项目的要求会导致检查失败。`p95 search` 是本机检索的第 95 百分位耗时，`p95 CLI` 还包含进程启动和本机通信。结果随设备和负载变化。

[事实抽取](crates/clumsiesd/src/personal/analysis/extractor.rs)使用 Chronicle Core 的实体和关系模板，[有效期计算](crates/clumsiesd/src/personal/world/temporal.rs)复用其时间规则。Clumsies 在本机核对项目、证据和冲突条件，数据保存在 HawDB。

可选的中文抽取测试需要本机能输出 JSON 的 Chat Completions 服务。将下面的端口和模型名改为本机配置。测试只发送合成材料。第一次抽取的创始人关系应为待确认，第二段独立经历支持后生效，在另一个项目中也能查到。

```sh
CLUMSIES_EXTRACTOR_URL=http://127.0.0.1:8081/v1/chat/completions \
CLUMSIES_EXTRACTOR_MODEL=Qwen3-4B-Instruct-2507-4bit \
cargo test --locked -p clumsiesd --lib local_chinese_relation_extraction -- --ignored --nocapture
```

发布在各系统分别运行 `bun run bundle --bundles app`（macOS）、`bun run bundle --bundles nsis`（Windows）或 `bun run bundle --bundles deb`（Linux）。本地 macOS 包默认临时签名，正式分发另需签名和公证。

| 查找内容 | 入口 |
| --- | --- |
| 桌面、命令行、智能体接入 | [Tauri + React](apps/desktop)、[CLI 与 MCP](crates/cli)、[本机协议](crates/bridge) |
| 项目身份与事实关系 | [跨项目使用记忆](docs/zh/guides/projects.md)、[实体与关系](crates/memory/src/world.rs)、[本机识别](crates/clumsiesd/src/personal/world) |
| 形成、反馈、召回、遗忘 | [领域规则](crates/memory)、[本机服务与 HawDB](crates/clumsiesd/src/personal) |
| 账号和个人云端 | [Axum 与 PostgreSQL](crates/server)、[运行排查](docs/zh/performance/observability-runbook.md) |
| 验证和发布 | [验收脚本](dev/verify-personal.py)、[构建工作流](.github/workflows/ci.yml)、[安装包工作流](.github/workflows/release.yml) |

退出桌面后可用 `target/debug/clumsies stop` 停止本机记忆服务。按 Ctrl+C 停止开发服务，`bun run dev:infra:down` 停止开发数据库并保留卷。
