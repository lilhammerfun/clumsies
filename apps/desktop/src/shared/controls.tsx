import { Dialog } from '@base-ui/react/dialog'
import { LoaderCircle, X, type LucideIcon } from 'lucide-react'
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
  onClick,
  disabled,
}: {
  label: string
  icon: LucideIcon
  onClick: () => void
  disabled?: boolean
}) {
  return (
    <button
      type="button"
      className="icon"
      aria-label={label}
      title={label}
      onClick={onClick}
      disabled={disabled}
    >
      <Icon />
    </button>
  )
}

export function CloseButton() {
  return (
    <Dialog.Close className="icon" aria-label="关闭" title="关闭">
      <X />
    </Dialog.Close>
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
  variant?: 'drawer' | 'dialog' | 'preferences' | 'search'
  busy?: boolean
}) {
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open && !busy) close()
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="backdrop" />
        <Dialog.Popup className={'overlay ' + variant}>
          <Dialog.Title className="sr-only">{title}</Dialog.Title>
          {children}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

export function Loading({ children = '正在读取…' }: { children?: ReactNode }) {
  return (
    <div className="loading" role="status">
      <LoaderCircle className="spin" />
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
        <button className="text" onClick={retry} type="button">
          重试
        </button>
      )}
    </div>
  )
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <h3>{title}</h3>
      {children}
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
        <button className="btn" onClick={onCancel} disabled={busy}>
          取消
        </button>
        <button
          className={'btn primary' + (danger ? ' destroy' : '')}
          disabled={busy}
          onClick={onConfirm}
        >
          {busy ? '处理中…' : action}
        </button>
      </div>
    </Overlay>
  )
}
