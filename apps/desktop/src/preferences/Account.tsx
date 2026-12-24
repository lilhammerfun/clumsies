import { Button } from '@/components/ui/button'
import { useMutation } from '@tanstack/react-query'
import { IconRefresh } from '@tabler/icons-react'
import { AccountAvatar, syncLabel } from '../account/Identity'
import { useLibrary } from '../data/library'
import { Failure } from '../shared/controls'
import type { SettingsProps } from './Preferences'
import { Setting, Toggle } from './Setting'

export function Account({ values, busy, update }: SettingsProps) {
  const { api, refresh, library, status } = useLibrary()
  const { account, sync } = library
  const manual = useMutation({ mutationFn: () => api.request('sync'), onSettled: refresh })
  const syncing = sync.in_progress || manual.isPending
  const pending = [
    sync.pending > 0 && sync.pending + ' 条变更待上传',
    sync.deletions > 0 && '其中 ' + sync.deletions + ' 条待删除',
    sync.pending_devices > 0 && sync.pending_devices + ' 台设备尚未收到最新内容',
  ]
    .filter(Boolean)
    .join('，')
  return (
    <>
      <div className="account-identity">
        <AccountAvatar />
        <strong dir="auto">{account.username}</strong>
      </div>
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
        label={syncLabel(library, manual.isPending)}
        description={
          <>
            {sync.devices > 0 && <>{sync.devices} 台设备，</>}
            {library.memories} 条记忆，{library.experiences} 段对话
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
        <Button
          variant="outline"
          disabled={!values.sync || busy || syncing}
          onClick={() => manual.mutate()}
        >
          <IconRefresh className={syncing ? 'spin' : ''} />
          立即同步
        </Button>
      </Setting>
      <Failure error={manual.error} />
      <small>Clumsies {status.version}</small>
    </>
  )
}
