import { cva } from 'class-variance-authority'

// Keep the same contour on native summaries, Base UI options and content rows.
export const itemVariants = cva('rounded-item', {
  variants: {
    variant: {
      action: 'ui-item ui-action',
      option: 'ui-item cursor-pointer outline-none data-[disabled]:opacity-50',
      record: 'ui-record',
    },
  },
  defaultVariants: { variant: 'action' },
})
