import { itemVariants } from './item'
import { Button as ButtonPrimitive } from '@base-ui/react/button'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from '@/lib/utils'

const buttonVariants = cva(
  'group/button inline-flex shrink-0 items-center justify-center rounded-control border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap transition-colors select-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 aria-invalid:border-destructive [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg]:size-4',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground hover:opacity-90',
        outline:
          'border-input bg-transparent hover:bg-muted hover:text-foreground aria-expanded:bg-muted',
        item: itemVariants({ className: 'text-foreground' }),
        ghost:
          'text-muted-foreground hover:bg-muted hover:text-foreground aria-expanded:bg-muted aria-expanded:text-foreground',
        destructive:
          'border-destructive text-destructive hover:bg-destructive hover:text-background',
        link: 'rounded-none text-wood underline-offset-4 hover:underline',
      },
      size: {
        default: 'h-9 gap-2 px-3.5',
        sm: 'h-8 gap-1.5 px-2.5 text-[13px]',
        lg: 'h-11 gap-2 px-5 text-[15px]',
        icon: 'size-9 [&_svg]:size-[19px]',
        'icon-sm': 'size-8',
        link: 'h-auto gap-1 px-0',
      },
    },
    defaultVariants: { variant: 'default', size: 'default' },
  },
)

function Button({
  className,
  variant = 'default',
  size = 'default',
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      data-variant={variant}
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
