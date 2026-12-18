# Install Clumsies and create a memory

Install the desktop app and sign in to connect your agents. Memories can sync between your devices. Original conversations stay on this device by default. The desktop interface is currently in Chinese.

## Install the desktop app

[Download the 0.21.1 preview](https://clumsies.ai/?lang=en#downloads) and select the installer for your system. The [SHA-256 file](https://clumsies.ai/downloads/0.21.1/SHA256SUMS) lists the expected checksums.

| System | Installation |
| --- | --- |
| macOS 12 or later, Apple silicon | Open the DMG and drag Clumsies into Applications. Intel Macs are unsupported |
| Windows x64 | Run the EXE installer. Requires WebView2 and the [Visual C++ x64 runtime](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) |
| Debian 13, x64 or ARM64 | Open the matching DEB in the system package installer and install its dependencies |

The macOS build has no Apple notarization. The Windows installer is unsigned. Keep system protections enabled if installation is blocked. Checksums only confirm that the download matches the published file.

If you see **重启并继续** (Restart and continue), close any older Clumsies windows and select that button to restart the local service. The first time you open your library, Clumsies updates the local index and keeps your memories and original messages. Older versions cannot open the upgraded library.

## Create a personal library

Open Clumsies and choose a sign-in method. The first successful sign-in creates an empty personal library.

- **Email**. Enter your address, select **发送验证码** (send code), enter the six digits and select **登录** (sign in).
- **Google or GitHub**. Choose the provider, authorize in the browser on this computer and return to Clumsies.

Use the same method each time. Signing in with an email code and with Google opens separate libraries even if the addresses match.

## Teach a preference

1. Choose **开始接入** in an empty library or open **设置 → 接入与导入** in the upper right. [Connect Codex or Claude Code](../guides/agent-runtime).
2. In a project, say “In this project, always use a table first when comparing options.” In Clumsies, choose **筛选记忆 → 偏好与要求** (preferences and instructions) at the top of the window. Open the new preference and expand **来源** (source) to read your original message.
3. Stay in the same project and start another conversation in the connected app. Ask it to compare local and cloud backups. Choose **筛选记忆 → 对话** (conversations), select the new request and expand **检索记录** (recall history). This shows what Clumsies offered. Check the answer to see how the agent used it.

## Correct the result

Open the preference and choose **更正** (edit). Ask the agent to explain constraints before presenting the table. Review the guidance, scope and project (**适用项目**), then choose **保存更正**. Future matches use the new version. You can still see the earlier version in **版本记录** and read the original message under **来源**. For facts shared across projects, see [Memory across projects](../guides/projects).

## Use a second computer

Sign in with the same method and account on both devices. Enable **设置 → 账号与同步 → 同步个人记忆** and authorize agents separately on the new device. [Check synchronization](../server).
