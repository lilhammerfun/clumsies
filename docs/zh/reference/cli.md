# 命令行

以下命令假设 `clumsies` 已在 PATH，且 `clumsiesd` 与它位于同一目录。源码运行可把命令替换为 `target/debug/clumsies`，Windows 使用 `.exe`。执行 `clumsies <命令> --help` 查看参数。默认输出格式化 JSON，加 `--json` 输出紧凑 JSON，发生错误时检查退出码和标准错误。

## 连接与查询

```sh
clumsies status
clumsies login --email you@example.com
clumsies list portrait
clumsies list search --search '比较方案' --limit 20
clumsies list experiences
clumsies sync
```

请将示例邮箱换成自己的地址，按提示输入六位验证码。也可以运行 `clumsies login --provider google` 或 `clumsies login --provider github`，在同一台电脑的浏览器中打开终端输出的链接。首次验证成功后自动注册。换设备时使用相同登录方式和账号。`status` 会按需启动后台服务。`logout` 清除本机登录并尝试注销云端会话。`stop` 仅停止进程，下一次访问可自动启动。
