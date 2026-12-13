# 接入智能体

登录 Clumsies，打开「设置 → 接入与导入」。在这里选择哪些应用可以使用你的记忆。授权只对当前账号和这台电脑生效。

## 在日常对话中使用

1. 在 Codex 或 Claude Code 旁点「接入」，核对将被修改的文件，选择「允许接入」。
2. 在 Codex 中打开 `/hooks`，在 Claude Code 中检查钩子设置。核对 `SessionStart`、`UserPromptSubmit`、`PostToolUse` 和 `Stop` 的命令路径，按应用提示，只信任已核对路径的本机 `clumsies hook`，然后新建会话。部分 Codex 版本还支持 `Interrupt`。Clumsies 和接入的应用都需要你确认。
3. 说出一条偏好，例如“以后比较方案时，先给我一张对比表。”在「经历」核对刚才的消息。另开一段对话，请智能体比较两种备份方式。回到「经历」，点开这次提问，展开「检索记录」。
4. 安装目录变化或升级后缺少 `SessionStart` 时，点「重连」并重新核对钩子。要停止接入，选择「断开」。已有记忆保留，可在[记忆详情](./memory)单独处理。

| 应用 | 默认配置文件 | 指定其他目录的环境变量 |
| --- | --- | --- |
| [Codex](https://developers.openai.com/codex/hooks/) | `~/.codex/hooks.json` | `CODEX_HOME` |
| [Claude Code](https://code.claude.com/docs/en/hooks) | `~/.claude/settings.json` | `CLAUDE_CONFIG_DIR` |

Clumsies 会保留配置文件中的其他设置。开启记忆检索后，每次提交问题，应用都会通过 `UserPromptSubmit` 调用本机服务。服务会核对当前账号、权限和记忆的适用条件。应用在本轮第一次请求模型前，通过 `additionalContext` 收到相关记忆。日常使用无需安装插件、调用 Skill 或配置 MCP。连接中断时仍可继续对话。

允许记录对话时，同一会话连续命中同一版本的长期记忆，后续提问可只传引用。会话恢复或压缩触发 `SessionStart` 时，Clumsies 会清除复用记录，下次提问命中时重新提供正文。已发给应用的内容仍可能出现在聊天历史中。

允许记录时，应用发回的工具状态和最终回答会保存在对应经历里。只有应用报告了实际使用情况，「检索记录」里才会显示是否采用。

## 导入已有对话

选择「经历 → 导入会话」，每次选取一个 Codex 或 Claude Code 的 JSONL 文件。确认是否保留原文、同步摘要或允许外部服务分析，再开始导入。Clumsies 只读取所选文件。

工具调用只保留工具名和状态。参数、终端输出和隐藏推理不导入，用户发言和可见回答里直接写出的内容仍会保留。结果会区分新写入、重复、跳过、无效行和仅保留片段的记录。中断后可以重试，已识别的相同事件只计入一次。导入旧对话不会重新执行里面的操作。

## 可选的记忆查询与使用反馈

需要追查来源或报告采用情况时，可以为 Codex 配置 MCP。插件中的 `personal-memory` Skill 只在显式调用时使用，无需在对话开始时调用。

先在 Clumsies 中授权 Codex。将 `clumsies` 和 `clumsiesd` 放在同一个目录，并确保 Codex 能通过 `PATH` 找到 `clumsies`。使用仓库里的 `packages/clumsies/mcp.json` 为 Codex 配置 MCP。安装插件本身不会授予记忆访问权限。

```json
{"mcpServers":{"clumsies":{"command":"clumsies","args":["mcp","--host","codex"]}}}
```

`memory_recall` 按当前任务召回，`memory_observe` 记录可见事件，`memory_adopt` 报告确实使用过的依据，`memory_learn` 提交有来源的推断。工具不能替你更改权限、删除经历或把模型推断声明为你亲口说过的要求。

## 配置可选的分析服务

本机规则可以从明确要求形成记忆，也可以识别部分反馈。若只想改善相似说法的匹配，在「设置 → 检索与保留」打开「按意思查找记忆」。首次需联网下载约 412 MiB 模型，向量计算和重排在本机执行。

需要判断复杂反馈或归纳多段经历时，可单独配置以下任一服务。先确认服务接收和保存个人信息的范围。

| 用途 | 本机后台进程读取的环境变量 | 允许发送的内容 |
| --- | --- | --- |
| SystemOne 快速判断 | `CLUMSIES_SYSTEMONE_URL` 指向支持 Choice 和 Score 的完整接口，可选 `CLUMSIES_SYSTEMONE_API_KEY` | 任务目标、上次行动、已知结果与预期、本次回复的片段。无法可靠判断时回到本机规则 |
| 事实抽取 | `CLUMSIES_EXTRACTOR_URL` 指向兼容 Chat Completions 的完整接口，`CLUMSIES_EXTRACTOR_MODEL` 为可返回 JSON 的模型名，可选 `CLUMSIES_EXTRACTOR_API_KEY` | 一条获准分析的用户消息，可附带至多两段相关经历的用户消息，以及各自的来源标识、目标、行动和结果摘要 |

1. 关闭桌面窗口，运行 `clumsies stop`。为启动 `clumsiesd` 的进程设置环境变量。使用 HTTPS，只有回环地址可用 HTTP。URL 不含登录信息、查询参数或片段。需要凭据时由本机密钥管理工具注入，服务收到 Bearer 令牌。
2. 在同一环境执行 `clumsies --json status`。`system_one` 和 `extractor` 显示配置的协议、主机和端口。`null` 表示未配置。此处只能确认配置已加载，服务能否返回有效判断需结合实际对话检查。
3. 登录后打开「设置 → 记忆权限」，确认「记录新对话」和「保留对话原文」已开启。核对接收方，再打开「允许外部服务分析对话」。这项许可同时覆盖表内已配置的服务和授权期间导入的会话，与同步原文和允许引用原话的开关相互独立。
4. 要停用分析，请关闭「允许外部服务分析对话」。待处理任务会被清空，已发出的片段无法收回。更换接口地址、增减服务或修改抽取模型后重启后台进程，原授权自动失效。只轮换同一服务的密钥可保留授权。

本机后台进程从桌面端或命令行启动。重启后若未读取到预期配置，可按[运行排查指南](../performance/observability-runbook)检查启动环境和日志。
