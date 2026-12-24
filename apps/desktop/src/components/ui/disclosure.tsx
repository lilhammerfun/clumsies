import { itemVariants } from './item'
import { Collapsible } from '@base-ui/react/collapsible'
import { IconChevronDown, type Icon } from '@tabler/icons-react'
import { useId, type ReactNode } from 'react'
import { Button } from './button'

// The panel mounts on demand, including any queries for the original text.
export function Disclosure({
  icon: Icon,
  label,
  hint,
  children,
}: {
  icon?: Icon
  label: string
  hint?: ReactNode
  children: ReactNode
}) {
  const hintId = useId()
  return (
    <Collapsible.Root className="disclosure">
      <Collapsible.Trigger
        aria-describedby={hint ? hintId : undefined}
        aria-label={label}
        render={<Button type="button" variant="item" />}
      >
        {Icon && <Icon className="text-muted-foreground" aria-hidden />}
        <span className="item-label">{label}</span>
        {hint && <small id={hintId}>{hint}</small>}
        <IconChevronDown className="chevron" aria-hidden />
      </Collapsible.Trigger>
      <Collapsible.Panel className="disclosure-body">{children}</Collapsible.Panel>
    </Collapsible.Root>
  )
}

export function ItemSummary({ children }: { children: ReactNode }) {
  return (
    <summary className={itemVariants()}>
      <span className="item-label">{children}</span>
      <IconChevronDown className="chevron" aria-hidden />
    </summary>
  )
}
