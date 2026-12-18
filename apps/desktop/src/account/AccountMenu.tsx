import { useMutation } from '@tanstack/react-query'
import { IconAlertCircle, IconLogout, IconSettings } from '@tabler/icons-react'
import { useState } from 'react'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { useLibrary } from '../data/library'
import { Confirm } from '../shared/controls'
import type { Section } from '../preferences/Preferences'
import { AccountAvatar, syncLabel } from './Identity'

type Props = {
  settings: (section: Section) => void
  signedOut: (remote: boolean) => void
}

export function AccountMenu({ settings, signedOut }: Props) {
  const { api, refresh, library } = useLibrary()
  const { account, sync, index } = library
  const [confirm, setConfirm] = useState(false)
  const logout = useMutation({
    mutationFn: () => api.request('logout'),
    onSuccess: async (remote) => {
      signedOut(remote)
      await refresh()
    },
  })
  const syncError = library.settings.values.sync && sync.last_error
  const warning = syncError ? '同步未完成' : index.last_error ? '搜索索引异常' : ''
  return (
    <div className="account-menu" data-tauri-drag-region="false">
      <DropdownMenu>
        <DropdownMenuTrigger
          render={<Button variant="ghost" className="account-trigger" />}
          aria-label={['账号菜单', account.username, warning].filter(Boolean).join('，')}
          title={account.username}
        >
          <AccountAvatar />
          {warning && <span className="account-alert" aria-hidden />}
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" sideOffset={6} className="w-64">
          <div className="account-summary">
            <strong dir="auto">{account.username}</strong>
            <small className={syncError ? 'red' : ''}>{syncLabel(library)}</small>
          </div>
          {index.last_error && (
            <DropdownMenuItem onClick={() => settings('recall')}>
              <IconAlertCircle className="red" aria-hidden />
              搜索索引异常
            </DropdownMenuItem>
          )}
          <DropdownMenuItem onClick={() => settings('account')}>
            <IconSettings aria-hidden />
            设置
            <kbd className="ml-auto font-sans text-xs text-muted-foreground" aria-hidden>
              {navigator.platform.includes('Mac') ? '⌘,' : 'Ctrl + ,'}
            </kbd>
          </DropdownMenuItem>
          <DropdownMenuItem
            onClick={() => {
              logout.reset()
              setConfirm(true)
            }}
          >
            <IconLogout aria-hidden />
            退出登录
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      {confirm && (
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
          onCancel={() => setConfirm(false)}
        />
      )}
    </div>
  )
}
