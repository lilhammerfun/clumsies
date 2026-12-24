# 在隔离环境中测试安装

> [!WARNING]
> **请勿使用当前版本。** 0.21 系列仍在重写中。请勿安装、连接日常使用的智能体、导入真实对话或用它打开旧版数据。

开发测试请使用独立的测试账号和智能体配置。个人记忆可以在自己的设备间同步，原始对话默认只保存在本机。

## 安装桌面端

到[官网下载 0.21.3 预览版](https://clumsies.ai/?lang=zh#downloads)，按操作系统与处理器选择安装包。可用同页的 [SHA-256 文件](https://clumsies.ai/downloads/0.21.3/SHA256SUMS)核对下载内容。

| 系统 | 安装方式 |
| --- | --- |
| macOS 12 及以上，Apple 芯片 | 打开 DMG，把 Clumsies 拖入「应用程序」。尚未提供 Intel 版 |
| Windows x64 | 运行 EXE 安装向导。需要 WebView2 和 [Visual C++ x64 运行库](https://learn.microsoft.com/zh-cn/cpp/windows/latest-supported-vc-redist) |
| Debian 13，x64 或 ARM64 | 用系统软件安装器打开对应的 DEB，允许安装所需依赖 |

macOS 预览版没有 Developer ID 签名，也未经 Apple 公证。首次打开时，系统可能会阻止启动。遇到提示时，请参阅 [Apple 的安全说明](https://support.apple.com/zh-cn/102445)。

Windows 安装包未签名。请保留系统保护设置。SHA-256 校验只能确认文件与发布版本一致。

如果启动时提示升级个人库，请关闭旧版窗口，选择「重启并继续」。升级会更新本机索引，保留已有记忆和原文。升级后的个人库只能用新版打开。

如果已能浏览记忆，只在「连接模型」时提示重启，选择「重启并继续」即可进入模型设置。macOS 可能会要求你确认是否允许 `clumsiesd` 从钥匙串读取 Clumsies 的登录凭据。

## 创建个人库

打开 Clumsies，任选一种方式登录。首次验证成功会创建一个空白个人库。

- **邮箱**。输入邮箱，点「发送验证码」，填入收到的六位数字并点「登录」。
- **Google 或 GitHub**。点对应的登录按钮，在这台电脑的浏览器中授权，完成后返回 Clumsies。

以后登录请使用同一种方式。同一邮箱分别用验证码和 Google 登录会打开两个独立的个人库。

## 在下一次对话中找回偏好

1. 在「设置记忆空间」选择 Codex 或 Claude Code，按[接入指南](../guides/agent-runtime)允许接入。已有图谱时从头像打开「设置 → 接入与导入」。本例使用本机规则。如需提取对话中的对象和关系，点[「连接模型」](../guides/agent-runtime#model)，先测试连接，再选择是否处理已有对话。
2. 在一个项目里新建对话，告诉智能体“以后在这个项目里比较方案，先给我表格。”回到 Clumsies，在顶部选择「筛选记忆 → 偏好与要求」，点开这条偏好。点「查看原话」，核对记录的内容。
3. 在同一项目另开一段对话，或用另一个已接入的应用打开同一项目，问“比较一下本地备份和云备份。”选择「筛选记忆 → 对话」，选中这次提问，展开「检索记录」。这里能看到 Clumsies 提供了哪些内容。智能体是否照做，还要看它的回答。

## 试一次更正

在顶部搜索“对比表”，打开这条偏好，点「更多操作 → 更正记忆」，把要求改成“比较方案时先说明限制条件，再列对比表”。检查「给智能体的建议」、「适用范围」和「适用项目」，点「保存更正」。下次比较方案时，Clumsies 会提供改过的内容。你可以在「版本记录」查看旧要求，点「查看原话」核对当初的说法。要试试跨项目查找事实，见[在不同项目中使用记忆](../guides/projects)。

## 在另一台电脑上使用

在两台电脑上用同一种方式登录同一账号，然后在「设置 → 账号与同步」开启「同步个人记忆」。在新电脑上还要单独连接应用。[查看同步步骤](../server)

## 从源码运行

准备好 rustup、Bun 1.3.5、运行中的 Docker Compose v2 和 [Tauri 2 平台依赖](https://v2.tauri.app/start/prerequisites/)。在仓库根目录运行以下命令。未指定 `DATABASE_URL` 时，脚本会创建开发用 PostgreSQL。

```sh
bun install --frozen-lockfile
bun run dev:server
```

在第二个终端进入同一目录，确认健康检查返回 `ok`，再启动桌面端。

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

默认开发数据库未配置 Resend 时，服务终端会显示 `Local development inbox` 链接。使用测试邮箱发送验证码，打开或刷新该链接读取最新邮件。开发版数据与正式账号分开。

### 在命令行体验一次检索

也可以在一个**尚未连接任何应用的测试账号**运行以下命令。使用 UTF-8 终端，从仓库根目录执行。`hosts` 会覆盖本机授权列表，仅为此例添加 `demo`。关闭窗口不会关闭本机服务。

```sh
echo '{"hosts":["demo"]}' | target/debug/clumsies configure
echo '以后在这个项目里比较方案，先给我表格。' | target/debug/clumsies prompt --host demo --project 星河 --session first --event user-1
target/debug/clumsies list instructions
echo '比较两种存储方案' | target/debug/clumsies recall --host demo --project 星河 --session second --event lookup-1
target/debug/clumsies sync
```

1. `list instructions` 中应有一条 `active` 记忆，适用项目为“星河”，条件为“比较方案”。
2. `hits` 应包含对应记忆和来源。`record.allowance` 区分本次可用时间和最大预算，实际耗时见 `elapsed_us`。新建索引尚未就绪时先检查 `status`，再用新的事件编号重试。
3. `pending` 为 0 表示本机待发送变更已处理完。跨设备接收进度另看 `pending_devices`。可用 `echo '{"hosts":[]}' | target/debug/clumsies configure` 撤销示例授权。

### 停止运行

关掉窗口，执行 `target/debug/clumsies stop`。在服务终端按 Ctrl+C。运行 `bun run dev:infra:down` 停止开发数据库并保留数据卷。
