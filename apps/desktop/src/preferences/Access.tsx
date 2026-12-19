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

function permissions({ observe, recall, budget_ms }: SettingsProps['values']) {
  const lookup = recall && budget_ms > 0
  if (observe && lookup) return '允许记录对话和查找记忆'
  if (observe) return '仅允许记录对话'
  if (lookup) return '仅允许查找记忆'
  return '记录和检索均已暂停'
}

function useHostConnection() {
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
  return {
    change,
    connect,
    confirmation: pending && (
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
    ),
  }
}

export function HostPicker() {
  const { library } = useLibrary()
  const { change, connect, confirmation } = useHostConnection()
  const allowed = library.settings.values.hosts
  return (
    <div className="host-options">
      {hosts.map((host) => (
        <Button
          key={host}
          variant="outline"
          size="sm"
          disabled={connect.isPending}
          onClick={() => change(host, true)}
        >
          {allowed.includes(host) ? '重连 ' : ''}
          {hostName(host)}
        </Button>
      ))}
      {confirmation}
    </div>
  )
}

export function Access({ values, busy, update }: SettingsProps) {
  const { library } = useLibrary()
  const { change, connect, confirmation } = useHostConnection()
  const other = values.hosts.filter((host) => !hosts.some((h) => h === host))
  return (
    <>
      {hosts.map((host) => {
        const active = values.hosts.includes(host)
        const broken = active && library.installed_hosts && !library.installed_hosts.includes(host)
        return (
          <Setting
            key={host}
            label={hostName(host)}
            description={
              broken
                ? '未找到当前账号的接入配置，请重连。'
                : active
                  ? permissions(values)
                  : undefined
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
            ? '接入设置已保存。若应用请求授权，请先核对 Clumsies 的命令路径。'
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
      <small>关闭窗口后，接入设置仍然有效。你可以在「记忆权限」中调整访问范围。</small>
      {confirmation}
    </>
  )
}
