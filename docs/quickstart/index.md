# Isolated installation test

> [!WARNING]
> **Do not use this version.** The 0.21 rewrite is experimental. Do not install it, connect your everyday agents, import real conversations, or open an existing library with it.

For development tests, use a disposable account and a separate agent profile. Memories can sync between your devices. Original conversations stay on this device by default. The desktop interface is currently in Chinese.

## Install the desktop app

[Download the 0.21.3 preview](https://clumsies.ai/?lang=en#downloads) and select the installer for your system. The [SHA-256 file](https://clumsies.ai/downloads/0.21.3/SHA256SUMS) lists the expected checksums.

| System | Installation |
| --- | --- |
| macOS 12 or later, Apple silicon | Open the DMG and drag Clumsies into Applications. Intel Macs are unsupported |
| Windows x64 | Run the EXE installer. Requires WebView2 and the [Visual C++ x64 runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) |
| Debian 13, x64 or ARM64 | Open the matching DEB in the system package installer and install its dependencies |

This macOS preview has no Developer ID signature or Apple notarization. If macOS blocks the first launch, see [Apple’s guide to opening apps safely](https://support.apple.com/en-us/102445).

The Windows installer is unsigned. Keep system protections enabled. A matching SHA-256 checksum only confirms that the file matches the published download.

If Clumsies asks to upgrade your library at startup, close any older Clumsies windows and choose **重启并继续** (Restart and continue). The upgrade updates your local index and keeps your memories and original messages. Older versions cannot open the upgraded library.

If you can already browse memories and see the restart prompt only when connecting a model, choose **重启并继续** to open model settings. macOS may ask you to let `clumsiesd` read your Clumsies sign-in credentials from Keychain.

## Create a personal library

Open Clumsies and choose a sign-in method. The first successful sign-in creates an empty personal library.

- **Email**. Enter your address, select **发送验证码** (send code), enter the six digits and select **登录** (sign in).
- **Google or GitHub**. Choose the provider, authorize in the browser on this computer and return to Clumsies.

Use the same method each time. Signing in with an email code and with Google opens separate libraries even if the addresses match.

## Teach a preference

1. In **设置记忆空间**, [connect Codex or Claude Code](../guides/agent-runtime). If the graph is visible, choose **设置 → 接入与导入** from the avatar menu. This example uses local rules. To extract entities and relationships, [connect a model](../guides/agent-runtime#model), test the connection and choose whether to include existing conversations.
2. In a project, say “In this project, always use a table first when comparing options.” In Clumsies, choose **筛选记忆 → 偏好与要求** (preferences and instructions) at the top of the window. Open the new preference and choose **查看原话** to read your original message.
3. Stay in the same project and start another conversation in either connected app. Ask it to compare local and cloud backups. Choose **筛选记忆 → 对话** (conversations), select the new request and expand **检索记录** (recall history). This shows what Clumsies offered. Check the answer to see how the agent used it.

## Correct the result

Open the preference and choose **更多操作 → 更正记忆** (edit). Ask the agent to explain constraints before presenting the table. Review the guidance, scope and project (**适用项目**), then choose **保存更正**. Future matches use the new version. You can still see the earlier version in **版本记录** and read the original message under **查看原话**. For facts shared across projects, see [Memory across projects](../guides/projects).

## Use a second computer

Sign in with the same method and account on both devices. Enable **设置 → 账号与同步 → 同步个人记忆** and authorize agents separately on the new device. [Check synchronization](../server).

## Run a source build

Install rustup, Bun 1.3.5, Docker with Compose v2 and the [native Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). In the repository root run the following commands. The script creates a development PostgreSQL instance when `DATABASE_URL` is unset. Without Resend credentials it also prints a **Local development inbox** link. Send a code to a test address and refresh that page to read it.

```sh
bun install --frozen-lockfile
bun run dev:server
```

In a second terminal at the same root, verify the response includes `ok`, then start the desktop.

```sh
curl -fsS http://127.0.0.1:8080/health
bun run dev
```

### Run the example without editing host files

For this example only, use a **new test account with no connected hosts**. Setting `hosts` replaces the local allowlist. The following UTF-8 inputs say “In this project, give me a table first for comparisons” and “Compare two storage options.”

```sh
echo '{"hosts":["demo"]}' | target/debug/clumsies configure
echo '以后在这个项目里比较方案，先给我表格。' | target/debug/clumsies prompt --host demo --project 星河 --session first --event user-1
target/debug/clumsies list instructions
echo '比较两种存储方案' | target/debug/clumsies recall --host demo --project 星河 --session second --event lookup-1
target/debug/clumsies sync
```

The result should include an active comparison rule for 星河. Find the rule and its sources in `hits`. The lookup records its allowance in `record.allowance` and elapsed time in `elapsed_us`. If the index is still building, check `status` and retry with a fresh event ID. A `pending` count of zero means the local queue drained. Check `pending_devices` separately. Remove the test grant with `echo '{"hosts":[]}' | target/debug/clumsies configure`.

### Shut down

Close the window and run `target/debug/clumsies stop`. Stop the service with Ctrl+C and run `bun run dev:infra:down` to keep the database volume while shutting down development infrastructure.
