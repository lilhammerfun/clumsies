import type * as React from "react"
import { Input as InputPrimitive } from "@base-ui/react/input"
import { cn } from "@/lib/utils"

function Input({ className, type, ...props }: React.ComponentProps<"input">) {
  return (
    <InputPrimitive
      type={type}
      data-slot="input"
      className={cn(
        "h-10 flex w-full min-w-0 rounded-control border border-input bg-background px-3 py-2 text-sm font-normal text-foreground transition-colors placeholder:text-muted-foreground focus:border-ring focus:outline-none disabled:opacity-50 aria-invalid:border-destructive",
        className
      )}
      {...props}
    />
  )
}

export { Input }
