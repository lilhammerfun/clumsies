# Clumsies

[English](README.md) · 简体中文 · [文档](docs/zh/index.md) · [官网](https://clumsies.ai/)

Clumsies 是为 Codex 和 Claude Code 开发的免费开源个人记忆系统。它从你授权的对话中提取事实、偏好和指令，构建个人知识图谱，供智能体在后续会话中检索。

> [!WARNING]
> **请勿使用 0.21 预览版。** 当前版本仍在实验性重写阶段。请勿安装、接入日常使用的智能体、导入真实对话或用它打开已有数据。
>
> 请单独备份 0.20 的数据。新版没有提供从团队库到个人库的自动迁移流程。

## 为什么改变方向

[Clumsies 0.20](https://github.com/lilhammerfun/clumsies/tree/v0.20.9) 帮助团队评审和发布 Markdown 规范。很多决定和个人偏好只在对话中提过，从未写进共享文档。换个智能体或项目，你就得重新解释一遍。

从 0.21 开始，Clumsies 为每个账号建立个人记忆图谱。新版移除了团队规范库、草稿评审和发布流程。你可以决定哪些对话用于形成记忆，也能查看智能体当时收到了哪些内容。

## 一条记忆如何生效

你在「星河」项目里告诉 Codex，**「晨光」项目的测试环境用 SQLite**。几天后，你在「晨光」里打开 Claude Code，询问怎样配置测试数据库。

- **按项目召回。** 这句话说在「星河」，描述的却是「晨光」。Clumsies 可以找回「晨光」的数据库信息，同时让「星河」的回答格式要求只在「星河」生效。
- **核对来源。** 沿图谱中的数据库关系找到原话。如果智能体误以为生产环境也用 SQLite，你可以检查记忆里是否漏掉了「测试环境」这个条件。
- **更正错误。** 你可以修改或撤销这条记忆。版本记录保留修改前的内容，对话的检索记录则显示 Clumsies 当时提供给智能体的版本。

![个人记忆图谱中的对象和关系](docs/public/space.png)

[跨项目记忆](docs/zh/guides/projects.md) · [更正与删除](docs/zh/guides/memory.md) · [记忆强度与遗忘](docs/zh/technical/retention.md)

## 数据去向与模型费用

桌面端在本机检索记忆。开启同步后，记忆、摘要和来源信息可能会上传。完整对话原文默认只保存在本机，摘要中仍可能包含原话片段。

提取实体和关系需要连接模型。你可以在本机运行模型。使用外部服务时，提供商可能收到对话内容并按用量收费。详见[智能体与模型设置](docs/zh/guides/agent-runtime.md)和[账号与同步](docs/zh/server.md)。

## 贡献者快速开始

请仅在隔离的开发环境中使用虚构数据。安装 rustup 和本机链接器后，在仓库根目录运行以下命令。[工具链配置](rust-toolchain.toml)指定了 Rust 1.98.0。

```sh
cargo test --locked -p clumsies-memory --lib
```

这些测试无需账号、Docker 或模型密钥。通过时会显示 `test result: ok`。其中一项测试会检查引用别人的话或提出临时要求时，系统是否误将其记为长期指令。

### 桌面端开发

准备好 [Tauri 2 系统依赖](https://v2.tauri.app/start/prerequisites/)、Bun 1.3.5 和带 Compose v2 的 Docker。启动 Docker，保持 `DATABASE_URL` 未设置，让开发服务器自行启动 PostgreSQL 实例。其他选项见[配置示例](.env.example)。

```sh
bun install --frozen-lockfile
bun run dev:server
```

在仓库根目录打开第二个终端。确认 API 返回 `"status":"ok"` 后，启动桌面端。

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

桌面端界面为中文。使用默认数据库且未配置 Resend 时，打开服务端终端里的 **Local development inbox** 链接即可获取测试登录验证码。[第一条记忆示例](docs/zh/quickstart/index.md)提供了演示用的宿主，无需改动日常智能体配置。

## 开发与验证

| 模块 | 源码 |
| --- | --- |
| 桌面端与智能体接入 | [Tauri 与 React](apps/desktop) · [CLI 与 MCP](crates/cli) · [宿主接入](crates/bridge) |
| 记忆形成与召回 | [领域规则](crates/memory) · [本地服务与 HawDB](crates/clumsiesd/src/personal) |
| 账号与同步 | [Axum 与 PostgreSQL](crates/server) |

在仓库根目录运行桌面端检查。最后一条命令会用同一组[虚构对话](crates/clumsiesd/src/personal/tests/quality.json)对比实时接入和历史导入的结果。

```sh
bun run check
bun run test
bun run build
bun run verify:memory
```

完整检查见[记忆质量评估](docs/zh/technical/evaluation.md)和 [CI](.github/workflows/ci.yml)。[反馈问题](https://github.com/lilhammerfun/clumsies/issues)时，请使用虚构示例，去掉凭据与私人对话。

## 许可证

[MIT](LICENSE)
