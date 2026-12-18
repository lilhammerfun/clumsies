import { itemVariants } from '@/components/ui/item'
import { Switch } from '@/components/ui/switch'
import { useId, type ReactNode } from 'react'

export function Setting({
  label,
  description,
  children,
}: {
  label: string
  description?: ReactNode
  children: ReactNode
}) {
  return (
    <div className={itemVariants({ variant: 'record', className: 'setting' })}>
      <div>
        <strong>{label}</strong>
        {description && <small>{description}</small>}
      </div>
      {children}
    </div>
  )
}

export function Toggle({
  label,
  description,
  checked,
  disabled,
  change,
}: {
  label: string
  description?: ReactNode
  checked: boolean
  disabled?: boolean
  change: (value: boolean) => void
}) {
  const id = useId()
  return (
    <div className={itemVariants({ variant: 'record', className: 'setting' })}>
      <div>
        <strong id={id}>{label}</strong>
        <small id={id + '-hint'}>{description}</small>
      </div>
      <Switch
        aria-labelledby={id}
        aria-describedby={id + '-hint'}
        checked={checked}
        disabled={disabled}
        onCheckedChange={change}
      />
    </div>
  )
}
