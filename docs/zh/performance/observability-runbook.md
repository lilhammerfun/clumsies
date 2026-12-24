# 故障排查

> [!WARNING]
> 实验版，请勿使用。本文仅供开发者使用虚构数据进行隔离测试。

先确认账号、设备和记忆的当前版本。排查时保留错误码、时间、版本号及请求 ID。对外提供材料前移除用户名、路径、提问、对话原文、令牌和连接串。

## 本机服务没有响应

在应用安装目录或源码构建的 `target/debug` 下运行 `./clumsies status`。如设置了 `CLUMSIES_HOME`，所有入口必须使用同一绝对路径。macOS 和 Linux 要求本机目录仅本人可访问。关闭窗口后执行 `./clumsies stop`，再启动 `./clumsies status`。如返回 `library: null`，说明服务可用，需重新登录。

下表是正式版路径。调试版使用独立的后台服务和登录状态，查日志时将 `Personal` 换成 `Personal Dev`。

| 系统 | 默认日志 |
| --- | --- |
| macOS | `~/Library/Application Support/Clumsies/Personal/clumsiesd.log` |
| Linux | `$XDG_DATA_HOME/Clumsies/Personal/clumsiesd.log`，未设置时从 `~/.local/share` 开始 |
| Windows | `%LOCALAPPDATA%\Clumsies\Personal\clumsiesd.log` |

指定数据目录后日志为 `CLUMSIES_HOME` 下的 `clumsiesd.log`。修改 `CLUMSIES_LOG` 之后重启后台服务才生效。检查应用自带的 CLI 与后台程序是否成套。升级后如仍指向旧路径，到「接入与导入」重新连接应用。

## 有记忆，回答却没有使用

1. 在「筛选记忆 → 对话」查找这次提问。找不到时，确认当前账号已接入该应用，应用已信任钩子，并且「设置 → 记忆权限 → 记录新对话」已开启。
2. 展开「检索记录」。如果没有提供预期的记忆，检查它的适用项目、匹配条件和例外。核对原话中提到的项目是否只是举例，并检查「版本记录」中的生效区间。确认「允许智能体查找记忆」已开启，且「检索时间上限」大于 0。如果应用还没报告是否采用，请核对实际回答。
3. 检查 `library.index`。模型准备期间仍有关键词检索。若索引异常，执行 `./clumsies rebuild`，等待 `ready` 且 `pending` 归零。重建索引无法恢复已删除的原文。
4. 若只缺原文，检查原设备是否保留了对话原文，两台设备是否开启了「同步对话原文」。如果能看到原文，但智能体无法引用，检查「允许智能体引用原话」。

## 检索返回空结果

调用命令行或 MCP 时，先保留出现问题的那一次返回值。新的查询可能使用不同的时间额度或索引，不能替代原始记录。重点查看 `record.reason`。

- `deadline` 表示本轮时间已到。例如额度 40 毫秒，目标解析结束时已经过去 47 毫秒，可能还没来得及检查候选。先看 `allowance.allowance_ms` 和 `elapsed_us`，注意两者单位不同。一次超时不会导致删除。
- `no_match` 表示本轮没有找到可提供的内容。核对目标、来源、有效时间、条件和例外。
- `unavailable` 表示部分记忆暂时读不到。查看 `missing` 和相同时段的本机日志。

如果 `offered` 已有内容，请查看[如何区分提供与采用](../technical/retrieval#trace)。如果两个人名字相同，先根据原话确认查的是哪一个人，再检查与目标项目相连的关系。

## 同步未完成

`./clumsies sync` 可发起一次交换。`pending` 表示本机待上传数量，`pending_devices` 表示尚未跟上最新版本的设备。查看 `last_error`，确认设备都已联网、通过同一方式登录同一账号并启用同步。出现身份失效时重新登录。

## 开发与运维检查

开发人员和云端运维人员可在运行服务的机器检查以下入口。仅数据库用容器时，API 日志在 `bun run dev:server` 终端。最后一条只用于 API 也运行在 Compose 中的情形。

```sh
curl -i http://127.0.0.1:8080/health
docker compose ps
docker compose logs --tail 80 postgres
docker compose logs --tail 80 server
```

服务应返回 HTTP 200、`status=ok` 和 `x-request-id`。用同一请求的 ID 在 API 日志里查状态与耗时，经 Caddy 时使用入口生成的 ID。健康检查只能证明该次探测成功，需用一次真实同步核对业务。启用监控后，先看采集成功时间，再看 `clumsies_pending_devices` 和 `clumsies_pending_privacy_devices`。采集失败时缺失样本不能当成零。
