# Install Clumsies and create a memory

Install the desktop app and sign in to connect your agents. Memories can sync between your devices. Original conversations stay on this device by default. The desktop interface is currently in Chinese.

## Install the desktop app

The desktop app runs on macOS, Windows and Linux. [Download Clumsies](https://clumsies.ai/?lang=en#downloads), then sign in with an email code, Google or GitHub. First sign-in creates your personal library. Use the same method and account on every device.

## Create a personal library

Open Clumsies and choose a sign-in method. The first successful sign-in creates an empty personal library.

- **Email**. Enter your address, select **发送验证码** (send code), enter the six digits and select **登录** (sign in).
- **Google or GitHub**. Choose the provider, authorize in the browser on this computer and return to Clumsies.

Use the same method each time. Signing in with an email code and with Google opens separate libraries even if the addresses match.

## Teach a preference

1. Choose **开始接入** and [connect Codex or Claude Code](../guides/agent-runtime). To share preferences between them, connect both.
2. In a new conversation, say “Always use a table first when comparing options.” Open **画像** (portrait) and select the new preference. Choose **查看原话** to read your original message.
3. Start another conversation or switch to the other connected app. Ask it to compare local and cloud backups. Open **经历** (experiences), select the new request and expand **检索记录** (recall history). This shows what Clumsies offered. Check the answer to see how the agent used it.

## Correct the result

Open the preference in **记忆** (memories) and choose **更正**. Ask the agent to explain constraints before presenting the table. Review the guidance and scope, then choose **保存更正**. Future matches use the new version. You can still see the earlier version in **版本记录** and read the original message under **当时的对话**.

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
