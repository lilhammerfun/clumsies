import { itemVariants } from '@/components/ui/item'
import { IconVersions } from '@tabler/icons-react'
import { Disclosure } from '@/components/ui/disclosure'
import type { Revision } from '../data/contracts'
import { origins, time } from '../shared/format'
import { projectScope } from '../shared/knowledge'

export function VersionHistory({ revisions }: { revisions: Revision[] }) {
  return (
    <Disclosure icon={IconVersions} label="版本记录">
      {revisions
        .slice()
        .reverse()
        .map(({ id, at, origin, validity, period, earlier_periods, replaced, meaning }) => (
          <article
            className={itemVariants({ variant: 'record', className: 'history-entry' })}
            key={id}
          >
            <p>{meaning.statement}</p>
            <small>
              <span>{origins[origin]}</span>
              {(!period || period.recorded_at !== period.valid_at) && (
                <span>记录于 {time(period?.recorded_at ?? at, true)}</span>
              )}
              {replaced && <span>已被后续陈述取代</span>}
              <PreviousScope meaning={meaning} />
            </small>
            {period && (
              <p className="rationale">
                {replaced
                  ? '失效于 '
                  : validity === 'revoked'
                    ? '撤销于 '
                    : validity === 'needs_clarification'
                      ? '待确认，自 '
                      : '生效于 '}
                {periodRange(period.valid_at, period.invalid_at)}
              </p>
            )}
            {earlier_periods?.map(
              (previous, index) =>
                previous.invalid_at !== null && (
                  <small key={index}>
                    此前记录的结束时间为 {time(previous.invalid_at, true)}
                    {period?.expired_at != null &&
                      '，于 ' +
                        time(earlier_periods[index + 1]?.expired_at ?? period.expired_at, true) +
                        ' 更新'}
                  </small>
                ),
            )}
          </article>
        ))}
    </Disclosure>
  )
}

function PreviousScope({ meaning }: Pick<Revision, 'meaning'>) {
  if (meaning.only_here) return <span>仅限当时的对话</span>
  const { application } = meaning.claim ?? {}
  const project =
    application && application.status !== 'unspecified' ? projectScope(application, true) : ''
  const scope =
    ['相关实体', '通用'].includes(meaning.scope) || meaning.statement.includes(meaning.scope)
      ? ''
      : meaning.scope
  if (!scope && !project) return null
  return <span>{[scope, project].filter(Boolean).join('，')}</span>
}

function periodRange(start: number, end: number | null) {
  const from = time(start, true)
  if (end === null) return from
  const to = time(end, true)
  if (from === to && end > start && end - start < 60000) return from + '（不足 1 分钟）'
  return from + ' 至 ' + to
}
