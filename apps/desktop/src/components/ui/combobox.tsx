import { itemVariants } from './item'
import { Combobox as ComboboxPrimitive } from '@base-ui/react/combobox'
import type { RefObject } from 'react'
import { cn } from '@/lib/utils'

const Combobox = ComboboxPrimitive.Root
const ComboboxInput = ComboboxPrimitive.Input
const ComboboxList = ComboboxPrimitive.List

function ComboboxContent({
  anchor,
  className,
  ...props
}: ComboboxPrimitive.Popup.Props & { anchor: RefObject<HTMLElement | null> }) {
  return (
    <ComboboxPrimitive.Portal>
      <ComboboxPrimitive.Positioner
        anchor={anchor}
        align="start"
        sideOffset={7}
        data-slot="popup-positioner"
        className="isolate z-50 outline-none"
      >
        <ComboboxPrimitive.Popup
          data-slot="combobox-content"
          className={cn(
            'w-[var(--anchor-width)] max-h-[var(--available-height)] overflow-hidden rounded-popup border bg-popover p-[var(--item-inset)] text-foreground shadow-popup outline-none',
            className,
          )}
          {...props}
        />
      </ComboboxPrimitive.Positioner>
    </ComboboxPrimitive.Portal>
  )
}

function ComboboxItem({ className, ...props }: ComboboxPrimitive.Item.Props) {
  return (
    <ComboboxPrimitive.Item
      data-slot="combobox-item"
      className={cn(itemVariants({ variant: 'option' }), className)}
      {...props}
    />
  )
}

export { Combobox, ComboboxInput, ComboboxContent, ComboboxList, ComboboxItem }
