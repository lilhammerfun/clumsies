import { Avatar } from '@base-ui/react/avatar'
import { IconUser } from '@tabler/icons-react'
import type { Library } from '../data/contracts'
import { useLibrary } from '../data/library'
import { time } from '../shared/format'

export function AccountAvatar() {
  const { library } = useLibrary()
  const initial = library.account.username.trim().match(/[\p{L}\p{N}]/u)?.[0]
  return (
    <Avatar.Root data-slot="avatar" className="account-avatar" aria-hidden>
      <Avatar.Fallback>{initial?.toUpperCase() ?? <IconUser />}</Avatar.Fallback>
    </Avatar.Root>
  )
}

export function syncLabel({ sync, settings }: Library, starting = false) {
  if (!settings.values.sync) return '同步已暂停'
  if (sync.in_progress || starting) return '正在同步…'
  if (sync.last_error) return '上次同步未完成'
  if (sync.pending > 0) return '等待同步'
  return sync.last_success ? '上次同步 ' + time(sync.last_success, true) : '尚未完成首次同步'
}
