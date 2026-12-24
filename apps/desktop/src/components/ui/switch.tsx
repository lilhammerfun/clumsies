import { Switch as SwitchPrimitive } from "@base-ui/react/switch"
import { cn } from "@/lib/utils"

function Switch({
  className,
  size = "default",
  ...props
}: SwitchPrimitive.Root.Props & {
  size?: "sm" | "default"
}) {
  return (
    <SwitchPrimitive.Root
      data-slot="switch"
      data-size={size}
      className={cn(
        "group/switch inline-flex h-[22px] w-[38px] shrink-0 items-center rounded-full border-2 border-transparent bg-input transition-colors focus-visible:ring-2 focus-visible:ring-ring disabled:opacity-50 data-[checked]:bg-foreground data-[size=sm]:h-[18px] data-[size=sm]:w-[32px]",
        className
      )}
      {...props}
    >
      <SwitchPrimitive.Thumb
        data-slot="switch-thumb"
        className="pointer-events-none block size-[18px] rounded-full bg-background transition-transform data-[checked]:translate-x-4 group-data-[size=sm]/switch:size-3.5 group-data-[size=sm]/switch:data-[checked]:translate-x-3.5"
      />
    </SwitchPrimitive.Root>
  )
}

export { Switch }
