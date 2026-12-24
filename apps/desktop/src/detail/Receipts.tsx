import { useId, useState, type ReactNode } from 'react'
import { IconCheck, IconChevronDown, IconHistory } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import type { Id, Provided, Recall, Reference, Revision } from '../data/contracts'
import { useProvided } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { time } from '../shared/format'
import { projectScope } from '../shared/knowledge'

interface Props {
  records: Recall[]
  current: Id
  revision?: Revision
  hidden?: boolean
  more?: ReactNode
}

const reasons: Record<Recall['reason'], string> = {
  sufficient: '找到相关内容',
  no_match: '未找到相关记忆',
  deadline: '检索超时',
  unavailable: '暂时无法读取',
  stopped: '已停止检索',
  correction: '更正后停止检索',
  execution_error: '操作出错，停止检索',
  no_consent: '未授权检索',
}
const forms = { knowledge: '记忆', episode: '摘要', original: '原话' }
const milliseconds = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 1 })

function matches(a: Reference, b: Reference) {
  return a.id === b.id && a.revision === b.revision && a.form === b.form
}

function isCurrent(reference: Reference, current: Id) {
  return reference.form === 'knowledge' && reference.id === current
}

function adoption(used: Recall['used'], references: Reference[]) {
  if (used == null) return '采用情况未知'
  return references.some((ref) => used.some((entry) => matches(entry, ref))) ? '已采用' : '未采用'
}

export function Receipts({ records, current, revision, more, hidden }: Props) {
  const [earlier, setEarlier] = useState(false)
  if (hidden || !records.length) return null
  return (
    <section aria-label="这台电脑上的检索记录">
      <Receipt
        key={current + ':' + records[0].id}
        record={records[0]}
        current={current}
        revision={revision}
        latest
      />
      {records.length > 1 && (
        <Button
          variant="ghost"
          size="sm"
          className="w-full text-xs"
          aria-label="更早的检索记录"
          aria-expanded={earlier}
          onClick={() => setEarlier(!earlier)}
        >
          {earlier ? '收起' : '显示'}更早的检索记录
          <IconChevronDown aria-hidden className={earlier ? 'rotate-180' : ''} />
        </Button>
      )}
      {earlier &&
        records
          .slice(1)
          .map((record) => (
            <Receipt
              key={current + ':' + record.id}
              record={record}
              current={current}
              revision={revision}
            />
          ))}
      {(earlier || records.length === 1) && more}
    </section>
  )
}

type ReceiptProps = Pick<Props, 'current' | 'revision'> & { record: Recall }

function Receipt({ record, current, revision, latest }: ReceiptProps & { latest?: boolean }) {
  const [expanded, setExpanded] = useState(false)
  const hint = useId()
  const at = time(record.at, true)
  const count = record.offered.length
  // A conversation can show several unrelated offers. Only an exact knowledge
  // reference identifies which offered version of this memory was used.
  const own = record.offered.filter((ref) => isCurrent(ref, current))
  const outcome = !count
    ? reasons[record.reason]
    : own.length
      ? adoption(record.used, own)
      : '提供 ' + count + ' 条'
  const elapsed = milliseconds.format(record.elapsed_us / 1000)
  return (
    <article>
      <Button
        variant="item"
        aria-label={latest ? '检索记录' : '检索记录 ' + at}
        aria-describedby={hint}
        aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}
      >
        {latest && (
          <>
            <IconHistory aria-hidden className="text-muted-foreground" />
            检索记录
          </>
        )}
        <span
          id={hint}
          className="flex min-w-0 flex-1 flex-wrap items-center justify-between gap-x-2 text-xs font-normal text-muted-foreground"
        >
          <time dateTime={new Date(record.at).toISOString()} title={'本机检索于' + at}>
            {at}
          </time>
          <span className="ml-auto inline-flex items-center text-[13px]">
            {outcome === '已采用' && (
              <IconCheck aria-hidden className="mr-1 text-[var(--positive)]" />
            )}
            {outcome}
          </span>
        </span>
        <IconChevronDown className="chevron" aria-hidden />
      </Button>
      {expanded && (
        <div className="space-y-2 px-2 py-2 text-[13px] leading-5">
          <div className="flex flex-wrap gap-x-2 text-xs tabular-nums text-muted-foreground">
            <span>本机用时 {elapsed} 毫秒</span>
            <span>分配 {record.allowance.allowance_ms} 毫秒</span>
            <span>上限 {record.allowance.budget_ms} 毫秒</span>
            {record.response === 'expand' && <span>已根据反馈扩大检索</span>}
            {count > 0 && record.reason !== 'sufficient' && <span>{reasons[record.reason]}</span>}
          </div>
          {count > 0 && <Offered record={record} current={current} revision={revision} />}
        </div>
      )}
    </article>
  )
}

// Mount only on explicit expansion. The current item is never a substitute
// for an unavailable version from the original receipt.
function Offered({ record, current, revision }: ReceiptProps) {
  const query = useProvided(record.id)
  if (query.isPending) return <Loading />
  if (query.isError) return <Failure error={query.error} retry={() => void query.refetch()} />
  const data = query.data
  if (!data.length) return <small>无法核对当时提供的版本。</small>
  const here = (row: Provided) => isCurrent(row.reference, current)
  const rows = [...data.filter(here), ...data.filter((row) => !here(row))]
  return rows.map((row) => {
    const { item, changed, reference, content } = row
    const via = content?.via
    const basis = via && data.find((entry) => matches(entry.reference, via))?.content
    const own = here(row)
    const unchanged =
      own &&
      revision &&
      reference.revision === revision.id &&
      !changed &&
      !content?.partial &&
      !content?.historical &&
      content?.text === revision.meaning.statement
    return (
      <div
        key={[reference.id, reference.revision, reference.form].join(':')}
        className="space-y-1 text-xs leading-5 text-muted-foreground"
      >
        <div className="flex flex-wrap gap-x-2">
          {unchanged ? (
            <span className="inline-flex items-center gap-1 text-foreground">
              <IconCheck className="size-3.5 text-[var(--positive)]" aria-hidden />
              当时提供的内容与当前记忆一致
            </span>
          ) : (
            <span>{own ? '当时提供的记忆' : forms[reference.form]}</span>
          )}
          {!own && <span>{adoption(record.used, [reference])}</span>}
          {content?.partial && <span>片段</span>}
          {content?.historical && reference.form === 'knowledge' && <span>历史版本</span>}
          {changed && <span>之后已更新</span>}
        </div>
        {content ? (
          <>
            {!unchanged && (
              <blockquote
                dir="auto"
                className="whitespace-pre-wrap border-l-2 border-highlight pl-2.5 text-[13px] leading-5 text-foreground"
              >
                {content.text}
              </blockquote>
            )}
            {content.application && content.application.status !== 'unspecified' && (
              <p>
                {content.application.status === 'projects' ? '适用项目 ' : ''}
                {projectScope(content.application, true)}
              </p>
            )}
            {content.only_here ? (
              <p>只限当次对话</p>
            ) : (
              content.scope &&
              !['相关实体', '通用'].includes(content.scope) && <p>{content.scope}</p>
            )}
            {content.conditions.map((group, i) => (
              <p key={i}>需包含“{group.join('”或“')}”</p>
            ))}
            {!!content.exceptions.length && <p>不适用于 {content.exceptions.join('、')}</p>}
            {basis && <p>关联依据 {basis.text}</p>}
          </>
        ) : (
          <p>{item ? '无法核对当时提供的版本。' : '内容已删除，或本机没有副本。'}</p>
        )}
      </div>
    )
  })
}
