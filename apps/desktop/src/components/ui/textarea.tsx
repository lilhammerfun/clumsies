import type * as React from "react"
import { cn } from "@/lib/utils"

function Textarea({ className, ...props }: React.ComponentProps<"textarea">) {
  return (
    <textarea
      data-slot="textarea"
      className={cn(
        "min-h-20 resize-y flex w-full min-w-0 rounded-control border border-input bg-background px-3 py-2 text-sm font-normal text-foreground transition-colors placeholder:text-muted-foreground focus:border-ring focus:outline-none disabled:opacity-50 aria-invalid:border-destructive",
        className
      )}
      {...props}
    />
  )
}

export { Textarea }
