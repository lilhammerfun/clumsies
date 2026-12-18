import { Button } from '@/components/ui/button'
import { useMutation } from '@tanstack/react-query'
import { useState } from 'react'
import type { Host } from '../data/contracts'
import { useLibrary } from '../data/library'
import { Confirm } from '../shared/controls'
import { hostName } from '../shared/format'
import { ImportSession } from '../library/ImportSession'
import type { SettingsProps } from './Preferences'
import { Setting } from './Setting'

const hosts: Host[] = ['codex', 'claude']

export function Access({ values, busy, update }: SettingsProps) {
  const { api, refresh, library } = useLibrary()
  const [pending, setPending] = useState<{ host: Host; enabled: boolean }>()
  const connect = useMutation({
    mutationFn: ({ host, enabled }: { host: Host; enabled: boolean }) =>
      api.connect(library.settings, host, enabled),
    onSuccess: () => setPending(undefined),
    onSettled: refresh,
  })
  const change = (host: Host, enabled: boolean) => {
    connect.reset()
    setPending({ host, enabled })
  }
  const other = values.hosts.filter((host) => !hosts.some((h) => h === host))
  return (
    <>
      {hosts.map((host) => {
        const active = values.hosts.includes(host)
        return (
          <Setting
            key={host}
            label={hostName(host)}
            description={
              active
                ? host === 'codex'
                  ? '请在 Codex 中输入 /hooks，确认 Clumsies 的命令，再开始新对话。'
                  : '请在 Claude Code 中检查 Clumsies 的授权，再开始新对话。'
                : '发送消息时，Clumsies 会自动提供相关记忆，无需安装插件。'
            }
          >
            {active ? (
              <div className="row">
                <Button
                  variant="link"
                  size="link"
                  disabled={busy || connect.isPending}
                  onClick={() => change(host, true)}
                >
                  重连
                </Button>
                <Button
                  variant="outline"
                  disabled={busy || connect.isPending}
                  onClick={() => change(host, false)}
                >
                  断开
                </Button>
              </div>
            ) : (
              <Button
                variant="outline"
                disabled={busy || connect.isPending}
                onClick={() => change(host, true)}
              >
                接入
              </Button>
            )}
          </Setting>
        )
      })}
      {other.map((host) => (
        <Setting key={host} label={host} description="已通过命令行授权">
          <Button
            variant="outline"
            disabled={busy}
            onClick={() => update({ hosts: values.hosts.filter((v) => v !== host) })}
          >
            取消授权
          </Button>
        </Setting>
      ))}
      {connect.data && (
        <p className="notice" role="status">
          {connect.data.connected
            ? '已保存接入设置。授权后发一条消息，即可在搜索框查找这段对话。'
            : '已断开连接。原有记忆和对话已保留。'}
          <br />
          <small>
            配置文件 <code>{connect.data.file}</code>
          </small>
        </p>
      )}
      <Setting
        label="导入已有对话"
        description="只读取你选择的 Codex 或 Claude Code 会话文件（JSONL）。"
      >
        <ImportSession />
      </Setting>
      <small>关闭窗口后，已授权的应用仍能使用 Clumsies。断开连接会停止访问，并保留已有记忆。</small>
      {pending && (
        <Confirm
          title={(pending.enabled ? '接入 ' : '断开 ') + hostName(pending.host) + '？'}
          action={pending.enabled ? '允许接入' : '断开'}
          description={
            pending.enabled ? (
              <>
                Clumsies 将更新{' '}
                {pending.host === 'codex' ? 'Codex 的 hooks.json' : 'Claude Code 的 settings.json'}
                。应用将按「记忆权限」中的设置，分享你的提问、工具运行状态和最终回答，并接收相关记忆。如果已连接其他账号，将切换到当前账号。
              </>
            ) : (
              <>这个应用将无法在这台电脑上读取或添加你的记忆。已保存的记忆和对话会保留。</>
            )
          }
          busy={connect.isPending}
          error={connect.error}
          onCancel={() => setPending(undefined)}
          onConfirm={() => connect.mutate(pending)}
        />
      )}
    </>
  )
}
