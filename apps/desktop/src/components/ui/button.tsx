import { itemVariants } from './item'
import { Button as ButtonPrimitive } from '@base-ui/react/button'
import { cva, type VariantProps } from 'class-variance-authority'
import { cn } from '@/lib/utils'

const buttonVariants = cva(
  'group/button inline-flex shrink-0 items-center justify-center rounded-control border border-transparent bg-clip-padding text-sm font-medium whitespace-nowrap select-none focus-visible:ring-2 focus-visible:ring-ring disabled:pointer-events-none disabled:opacity-50 aria-invalid:border-destructive [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg]:size-4',
  {
    variants: {
      variant: {
        default: 'bg-primary text-primary-foreground enabled:hover:bg-[var(--action-hover)] enabled:active:bg-[var(--action-pressed)]',
        outline: 'ui-action border-input bg-transparent',
        item: itemVariants({ className: 'text-foreground' }),
        ghost: 'ui-action text-muted-foreground',
        destructive: 'ui-action border-destructive text-destructive',
        link: 'ui-action text-highlight',
      },
      size: {
        default: 'h-8 gap-1.5 px-3',
        sm: 'h-8 gap-1.5 px-2.5 text-[13px]',
        lg: 'h-[42px] gap-2 px-4 text-sm',
        icon: 'size-9 [&_svg]:size-[19px]',
        'icon-sm': 'size-8',
        link: '-mx-1.5 h-auto gap-1 px-1.5',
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
