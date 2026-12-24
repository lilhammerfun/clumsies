# 命令行

> [!WARNING]
> 实验版，请勿使用。本文仅供开发者使用虚构数据进行隔离测试。

以下命令假设 `clumsies` 已在 PATH，且 `clumsiesd` 与它位于同一目录。源码运行可把命令替换为 `target/debug/clumsies`，Windows 使用 `.exe`。执行 `clumsies <命令> --help` 查看参数。默认输出格式化 JSON，加 `--json` 输出紧凑 JSON，发生错误时检查退出码和标准错误。

## 连接与查询

```sh
clumsies status
clumsies login --email you@example.com
clumsies list instructions
clumsies list search --search '比较方案' --limit 20
clumsies list experiences
clumsies sync
```

请将示例邮箱换成自己的地址，按提示输入六位验证码。也可以运行 `clumsies login --provider google` 或 `clumsies login --provider github`，在同一台电脑的浏览器中打开终端输出的链接。首次验证成功后自动注册。换设备时使用相同登录方式和账号。`status` 会按需启动后台服务。`logout` 清除本机登录并尝试注销云端会话。`stop` 仅停止进程，下一次访问可自动启动。

## 按版本操作

从 `list` 或 `detail` 复制目标的 `id` 和 `version`。下表中大写参数均应替换。若出现版本冲突，重新读取后再决定是否继续。

| 操作 | 命令 |
| --- | --- |
| 详情与关联关系 | `clumsies detail ID` |
| 查看原话 | `clumsies source EVENT_ID`，续页传 `--version ORIGINAL_VERSION --offset NEXT` |
| 暂停和恢复 | `clumsies revoke ID VERSION`、`clumsies resume ID VERSION` |
| 手动保护 | `clumsies protect ID VERSION`，加 `--off` 取消 |
| 更正 | `clumsies correct ID VERSION` 从标准输入读取完整 `meaning` 对象。可从详情的 `document.fact.data.current.meaning` 复制 |
| 检查能否找回 | `clumsies assess ID VERSION --cue '线索'`。手动检查不会删除内容，也不累计失败。开启「记录新对话」后，检查成功会计入该版本的保留判断 |
| 仅删除原文 | `clumsies release EXPERIENCE_ID VERSION`，不可恢复 |
| 删除整条 | `clumsies delete ID VERSION`，不可恢复 |
| 调整上限 | `echo '{"budget_ms":250}' \| clumsies configure`。只修改传入字段 |
| 重建本机索引 | `clumsies rebuild`，通过 `status` 查看进度 |

## 核对同名对象

用 `clumsies nodes 林然` 查找候选对象。用 `clumsies node NODE_ID` 列出该对象涉及的记录，再用 `clumsies detail ID` 核对原话和关系。结果中的 `next` 有值时，用 `--offset NEXT` 查看下一页。相似拼写只用于查找。

如果两条关系分别属于两位同名者，选出要移给另一位的记录。将下面的占位符替换成查询返回的标识和版本。示例使用兼容 POSIX 的终端。

```sh
echo '{"from":"NODE_ID","action":{"op":"split"},"statements":[{"id":"ID","version":"VERSION"}]}' | clumsies identity
```

返回的 `node` 标识新对象，`statements` 列出改动后的版本。要撤销最近一次调整，把该标识作为 `from`，原样使用返回的 `statements`，将 `action` 改为 `{"op":"undo"}`。版本过期时先重新核对。拆分后如果原对象已改名或更正类型，撤销会被拒绝。确认两个对象确实相同后，可将拆出的对象合并到原对象，保留最新名称和类型。

合并重复对象使用 `{"op":"merge","into":"TARGET_NODE_ID"}`，改名使用 `{"op":"rename","name":"新名称"}`，改名时也可传入 `kind` 修正类型。合并和改名须列出源对象的全部有效记录，拆分只列出要移走的部分。一次最多调整 512 条。改动会随个人库同步，原始会话保持不变。

## 接入与报告

`connect codex`、`connect claude` 将更新[宿主文件](../guides/agent-runtime)。`disconnect` 加对应宿主名可断开。`import FILE.jsonl` 只读取指定文件。

`prompt` 记录用户输入并查找相关记忆。`observe` 仅记录可见事件。`recall` 可以独立查询，需核对历史时加 `--historical`，请求原话时加 `--quote` 并确保权限允许。三个命令都从标准输入读文本，使用 `--host`、`--session` 和稳定的 `--event`，重试同一事件不得换编号。`adopt` 从标准输入读取实际采用的引用数组，`learn` 读取带来源记录的推断。见[跨会话示例](../quickstart/)。

## 项目和历史查询

`prompt`、`observe` 和 `recall` 接受 `--project 项目名`。它描述发起对话的项目。原话可以另行指明要讨论的项目。省略此参数时，命令行不会擅自把当前目录当作项目。完整示例见[跨项目使用记忆](../guides/projects)。

| 查询参数 | 含义 |
| --- | --- |
| `--historical` | 将结果作为历史资料，供核对来源或过去的说法 |
| `--as-of 毫秒` | 按事实的有效时间查找。有效区间包含开始，不包含结束 |
| `--known-at 毫秒` | 只考虑该时间点已知的证据和变更。未传 `--as-of` 时也用它作为有效时间 |

时间参数使用非负 Unix 毫秒。两者可以组合，回答“截至上周，我们认为上个月生效的决定是什么”。结果中 `period` 记录有效区间和获知区间，`historical` 标明历史用途。`claim` 包含关系、参与者和项目条件。`sources` 指向原始观察事件，`via` 指向这次间接查找经过的关系。访问原文仍受权限和保留状态限制。

沿多条关系追溯历史时，传入 `--as-of` 或 `--known-at`。检索会按同一时间条件核对每条关系。只传 `--historical` 时，检索不会跨越第二条关系，以免拼接不同时期的记录。

MCP 的 `memory_recall` 接受对应的 `project`、`as_of`、`known_at`。普通对话由 Hook 直接提供适用内容。

参见[用两个时间点核对同一次变更](../technical/graph#time)和[读取检索记录](../technical/retrieval#trace)。
