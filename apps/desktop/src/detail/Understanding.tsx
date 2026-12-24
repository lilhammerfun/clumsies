import { IconAdjustmentsHorizontal, IconInfoCircle } from '@tabler/icons-react'
import { Disclosure } from '@/components/ui/disclosure'
import type { Revision } from '../data/contracts'
import { origins, time } from '../shared/format'
import { Attributes } from './NodePanel'
import type { usage } from './presentation'
import { MemoryStatus } from './MemoryStatus'

type Usage = ReturnType<typeof usage>

export function MemoryMeta({ revision, info }: { revision: Revision; info: Usage }) {
  const { origin, period, validity, replaced } = revision
  const { warning } = info
  const state = replaced ? 'superseded' : warning && validity === 'active' ? 'candidate' : validity
  const date = replaced
    ? '失效于'
    : validity === 'revoked'
      ? '撤销于'
      : state === 'active'
        ? '生效于'
        : '记录于'
  return (
    <div className="meta">
      <MemoryStatus state={state} label={warning} />
      {origin !== 'explicit' && <span>{origins[origin]}</span>}
      {period && (
        <time>
          {date} {time(period.valid_at, true)}
        </time>
      )}
      {!period && <time>{time(revision.at, true)}</time>}
      {period?.invalid_at != null && <time>截至 {time(period.invalid_at, true)}</time>}
    </div>
  )
}

export function MemoryNotes({ info: { warning, limit } }: { info: Usage }) {
  return (
    <>
      {warning && <p className="notice">{warning}，暂不用于新的请求。</p>}
      {limit && <p className="restriction">{limit}</p>}
    </>
  )
}

export function Rules({ info }: { info: Usage }) {
  const { instruction, details, matchRules } = info
  if (!details.length && !matchRules) return null
  const icon = instruction ? IconAdjustmentsHorizontal : IconInfoCircle
  const keywords = matchRules && (
    <Disclosure label="匹配词与例外" icon={details.length ? undefined : icon}>
      <Keywords {...matchRules} />
    </Disclosure>
  )
  if (!details.length) return keywords
  return (
    <Disclosure icon={icon} label={instruction ? '适用条件' : '记录依据'}>
      <Attributes rows={details} />
      {keywords}
    </Disclosure>
  )
}

function Keywords({ conditions, exceptions }: NonNullable<Usage['matchRules']>) {
  return (
    <dl className="keywords">
      {conditions.length > 0 && (
        <>
          <dt>{conditions.length === 1 ? '匹配任一说法' : '每组至少匹配一个词'}</dt>
          {conditions.map((group, i) => (
            <dd key={i}>{group.join('、')}</dd>
          ))}
        </>
      )}
      {exceptions.length > 0 && (
        <>
          <dt>遇到这些说法时不适用</dt>
          <dd>{exceptions.join('、')}</dd>
        </>
      )}
    </dl>
  )
}
