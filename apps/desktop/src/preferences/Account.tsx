import { useMutation } from '@tanstack/react-query'
import { RefreshCw } from 'lucide-react'
import { useState } from 'react'
import { useLibrary } from '../data/library'
import { Confirm, Failure } from '../shared/controls'
import { time } from '../shared/format'
import type { SettingsProps } from './Preferences'
import { Setting, Toggle } from './Setting'

export function Account({
  values,
  busy,
  update,
  signedOut,
}: SettingsProps & { signedOut: (remote: boolean) => void }) {
  const { api, refresh, library, status } = useLibrary()
  const { account, sync } = library
  const [exit, setExit] = useState(false)
  const logout = useMutation({
    mutationFn: () => api.request('logout'),
    onSuccess: async (remote) => {
      signedOut(remote)
      await refresh()
    },
  })
  const manual = useMutation({ mutationFn: () => api.request('sync'), onSettled: refresh })
  const syncing = sync.in_progress || manual.isPending
  const last = sync.last_success ? '上次同步 ' + time(sync.last_success, true) : '尚未完成首次同步'
  const pending = [
    sync.pending > 0 && sync.pending + ' 条变更待上传',
    sync.deletions > 0 && '其中 ' + sync.deletions + ' 条待删除',
    sync.pending_devices > 0 && sync.pending_devices + ' 台设备尚未收到最新内容',
  ]
    .filter(Boolean)
    .join('，')
  return (
    <>
      <Setting label={account.username} description={account.server}>
        <button className="btn" onClick={() => setExit(true)} disabled={busy}>
          退出登录
        </button>
      </Setting>
      <Toggle
        label="同步个人记忆"
        description="在登录同一账号的设备间共享记忆、对话摘要和来源信息。摘要可能包含部分原话。"
        checked={values.sync}
        disabled={busy}
        change={(sync) =>
          update(sync ? { sync } : { sync, sync_originals: false, auto_release: false })
        }
      />
      <Toggle
        label="同步对话原文"
        description="开启后，以前保存在这台电脑上的原文也会上传。关闭后停止同步原文，已经同步的副本会保留。"
        checked={values.sync_originals}
        disabled={!values.sync || busy}
        change={(sync_originals) => update({ sync_originals })}
      />
      <Setting
        label={
          !values.sync
            ? '同步已暂停'
            : sync.last_error
              ? '上次同步未完成'
              : syncing
                ? '正在同步…'
                : last
        }
        description={
          <>
            {sync.devices > 0 && <>{sync.devices} 台设备 · </>}
            {library.memories} 条记忆 · {library.experiences} 段经历
            {pending && (
              <>
                <br />
                {pending}
              </>
            )}
            {sync.last_error && (
              <>
                <br />
                {sync.last_error}
              </>
            )}
          </>
        }
      >
        <button
          className="btn"
          disabled={!values.sync || busy || syncing}
          onClick={() => manual.mutate()}
        >
          <RefreshCw className={syncing ? 'spin' : ''} />
          立即同步
        </button>
      </Setting>
      <Failure error={manual.error} />
      <small>Clumsies {status.version}</small>
      {exit && (
        <Confirm
          title="退出当前账号？"
          action="退出登录"
          busy={logout.isPending}
          description={
            <>
              {sync.pending > 0 && <>还有 {sync.pending} 条变更未上传。</>}
              记忆会保留在这台电脑上。重新登录前，已接入的应用无法读取或添加你的记忆。
            </>
          }
          error={logout.error}
          onConfirm={() => logout.mutate()}
          onCancel={() => setExit(false)}
        />
      )}
    </>
  )
}
