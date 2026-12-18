import { Dialog, DialogContent, DialogClose, DialogTitle } from '@/components/ui/dialog'
import { Button } from '@/components/ui/button'
import { IconLoader2, IconX, type Icon as TablerIcon } from '@tabler/icons-react'
import type { ReactNode } from 'react'
import { message } from '../data/desktop'

export function Brand() {
  return (
    <div className="brand">
      <img src="/mark.svg" width="31" height="31" alt="" />
      Clumsies
    </div>
  )
}

export function IconButton({
  label,
  icon: Icon,
  className,
  onClick,
  disabled,
}: {
  label: string
  icon: TablerIcon
  className?: string
  onClick: () => void
  disabled?: boolean
}) {
  return (
    <Button
      type="button"
      size="icon"
      variant="ghost"
      className={className}
      aria-label={label}
      title={label}
      onClick={onClick}
      disabled={disabled}
    >
      <Icon />
    </Button>
  )
}

export function CloseButton() {
  return (
    <DialogClose render={<Button variant="ghost" size="icon" />} aria-label="关闭" title="关闭">
      <IconX />
    </DialogClose>
  )
}

export function Overlay({
  title,
  children,
  close,
  variant = 'dialog',
  busy = false,
}: {
  title: string
  children: ReactNode
  close: () => void
  variant?: 'dialog' | 'preferences'
  busy?: boolean
}) {
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) close()
      }}
    >
      <DialogContent className={'overlay ' + variant} showCloseButton={false}>
        <DialogTitle className="sr-only">{title}</DialogTitle>
        {children}
      </DialogContent>
    </Dialog>
  )
}

export function Loading({ children = '正在读取…' }: { children?: ReactNode }) {
  return (
    <div className="loading" role="status">
      <IconLoader2 className="spin" />
      {children}
    </div>
  )
}

export function Failure({ error, retry }: { error: unknown; retry?: () => void }) {
  if (!error) return null
  return (
    <div className="error" role="alert">
      <span>{message(error)}</span>
      {retry && (
        <Button variant="link" size="link" onClick={retry} type="button">
          重试
        </Button>
      )}
    </div>
  )
}

export function Confirm({
  title,
  description,
  action,
  onConfirm,
  onCancel,
  busy,
  error,
  danger = false,
}: {
  title: string
  description: ReactNode
  action: string
  onConfirm: () => void
  onCancel: () => void
  busy: boolean
  error?: unknown
  danger?: boolean
}) {
  return (
    <Overlay title={title} close={onCancel} busy={busy}>
      <div className="between">
        <h2>{title}</h2>
        <CloseButton />
      </div>
      <div className="explain">{description}</div>
      <Failure error={error} />
      <div className="actions">
        <Button variant="outline" onClick={onCancel} disabled={busy}>
          取消
        </Button>
        <Button variant={danger ? 'destructive' : 'default'} disabled={busy} onClick={onConfirm}>
          {busy ? '处理中…' : action}
        </Button>
      </div>
    </Overlay>
  )
}
