import { itemVariants } from './item'
import { Select } from '@base-ui/react/select'
import { IconCheck, IconSelector } from '@tabler/icons-react'
import { useId } from 'react'
import { Button } from './button'

type Option = { value: string; label: string; disabled?: boolean }
type Props = {
  name: string
  label: string
  value: string
  options: Option[]
  onChange: (value: string) => void
}

export function SelectField({ name, label, value, options, onChange }: Props) {
  const id = useId()
  return (
    <Select.Root
      name={name}
      value={value}
      items={options}
      onValueChange={(v) => v != null && onChange(v)}
    >
      <div className="field-label">
        <span id={id}>{label}</span>
        <Select.Trigger
          aria-labelledby={id}
          render={
            <Button
              type="button"
              variant="outline"
              className="w-full min-w-0 justify-between bg-background px-3 font-normal"
            />
          }
        >
          <Select.Value className="ellipsize" />
          <IconSelector className="text-muted-foreground" aria-hidden />
        </Select.Trigger>
      </div>
      <Select.Portal>
        <Select.Positioner
          data-slot="popup-positioner"
          alignItemWithTrigger={false}
          align="start"
          sideOffset={5}
          className="isolate z-50"
        >
          <Select.Popup
            data-slot="select-content"
            className="w-[var(--anchor-width)] overflow-hidden rounded-popup border bg-popover p-[var(--item-inset)] shadow-popup outline-none"
          >
            <Select.List className="max-h-[min(260px,calc(var(--available-height)-16px))] overflow-y-auto overscroll-contain">
              {options.map(({ value, label, disabled }) => (
                <Select.Item
                  key={value}
                  value={value}
                  disabled={disabled}
                  className={itemVariants({ variant: 'option' })}
                >
                  <Select.ItemText className="ellipsize" title={label}>
                    {label}
                  </Select.ItemText>
                  <Select.ItemIndicator className="ml-auto">
                    <IconCheck className="size-4 text-highlight" />
                  </Select.ItemIndicator>
                </Select.Item>
              ))}
            </Select.List>
          </Select.Popup>
        </Select.Positioner>
      </Select.Portal>
    </Select.Root>
  )
}
