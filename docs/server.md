# Account and sync

> [!WARNING]
> Experimental build. Do not use. This page is for isolated tests with synthetic data only.

Each Clumsies account has a private memory library. Select your avatar in the upper right to see the current account and sync status. Choose **设置 → 账号与同步** (Account and sync) to manage sync on this computer.

## Sign in {#desktop}

| Method | Desktop action |
| --- | --- |
| Email | Enter your address, select **发送验证码** and submit the six digits from the latest email within 10 minutes |
| Google | Select **使用 Google 登录** and confirm your Google account in the browser on this computer |
| GitHub | Select **使用 GitHub 登录**, authorize Clumsies in the browser on this computer and return to the app |

Your first successful sign-in creates a library. Remember which method you used. If you started with Google, use Google and the same Google account on your next device. An email code opens a separate library even if the address matches.

Check the address and spam folder if mail is missing. You can resend after 60 seconds, up to five messages per hour per address. Resending invalidates the previous code. Five incorrect attempts require a new code.

Browser links expire in five minutes. Use **取消授权** to cancel a pending attempt before choosing another account.

## Sync another computer

1. On the first device, enable **同步个人记忆** (sync memories) under **设置 → 账号与同步**. Choose **立即同步** (sync now) and check for pending uploads or errors.
2. On the second device, use the same sign-in method and account, enable sync and choose **立即同步**. Use the search field at the top of the window to find a familiar preference.
3. Authorize your agents separately on the new device under **接入与导入**. Access permissions are local.

By default, memories, conversation summaries and source references sync. Summaries can include excerpts. Originals stay local by default. Read [what sync and deletion affect](./guides/memory) before enabling **同步对话原文** on both devices.

## Sign out or switch accounts

Sync pending changes before signing out. Select your avatar, choose **退出登录** (sign out) and confirm. Clumsies removes the local credential and stops agent access while retaining the local library. Another account opens a separate library. Sign back into the original account to return to its local records. If records are missing, check your sign-in method before [troubleshooting sync](./performance/observability-runbook).
