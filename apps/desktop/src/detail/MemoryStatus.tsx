import {
  IconAlertTriangle,
  IconBan,
  IconCircleFilled,
  IconClock,
  IconHistory,
} from '@tabler/icons-react'
import type { Validity } from '../data/contracts'
import { validity } from '../shared/format'

const icons = {
  active: IconCircleFilled,
  revoked: IconBan,
  candidate: IconClock,
  needs_clarification: IconAlertTriangle,
  superseded: IconHistory,
}

export function MemoryStatus({ state, label }: { state: Validity; label?: string }) {
  const Icon = icons[state]
  const description = label || validity[state]
  return (
    <span
      className="memory-status"
      data-state={state}
      title={description}
      role="img"
      aria-label={description}
    >
      <Icon aria-hidden />
    </span>
  )
}
