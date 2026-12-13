import { ChevronRight } from 'lucide-react'
import { useState } from 'react'
import type { Id, Recall } from '../data/contracts'
import { useProvided } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { time } from '../shared/format'

interface Props {
  current: Id
  open: (id: Id) => void
}
const reasons: Record<Recall['reason'], string> = {
  sufficient: '找到了相关内容',
  no_match: '没有找到相关记忆',
  deadline: '这次查找已到时限',
  unavailable: '暂时无法读取相关内容',
  stopped: '已按你的要求停止查找',
  correction: '你已给出更正，未继续查找',
  execution_error: '需要先纠正操作错误，未继续查找',
  no_consent: '没有获得查找记忆的权限',
}
const forms = { knowledge: '记忆', episode: '摘要', original: '原话' }

export function Receipts({ records, ...props }: Props & { records: Recall[] }) {
  return (
    <section aria-label="这台电脑上的检索记录">
      <small>这里只显示这台电脑上的记录。应用反馈了使用情况后，你才能看到哪些内容被采用。</small>
      {records.map((record) => (
        <Receipt key={record.id} record={record} {...props} />
      ))}
    </section>
  )
}

function Receipt({ record, ...props }: Props & { record: Recall }) {
  const [expanded, setExpanded] = useState(false)
  const adoption =
    record.used === null
      ? '应用尚未说明是否采用。'
      : record.used.length === 0
        ? '应用没有采用这些内容。'
        : '应用采用了其中 ' + record.used.length + ' 条。'
  const elapsed = (record.elapsed_us / 1000).toLocaleString('zh-CN', { maximumFractionDigits: 1 })
  return (
    <article className="receipt">
      <small>
        {time(record.at, true)}
        {record.response === 'expand' && ' · 根据你的反馈扩大了查找范围'}
      </small>
      {record.offered.length > 0 ? (
        <p>
          已向智能体提供 {record.offered.length} 条内容。{adoption}
        </p>
      ) : (
        <p>{reasons[record.reason]}。</p>
      )}
      {record.offered.length > 0 && (
        <>
          <button
            className="text link"
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            {expanded ? '收起' : '查看具体内容'}
            <ChevronRight />
          </button>
          {expanded && <Offered recall={record.id} {...props} />}
        </>
      )}
      <details className="criteria">
        <summary>检索用时 {elapsed} 毫秒</summary>
        {record.offered.length > 0 && <p>{reasons[record.reason]}。</p>}
        <p>
          你设置的上限是 {record.allowance.budget_ms} 毫秒。这次查找分配了{' '}
          {record.allowance.allowance_ms} 毫秒。
        </p>
      </details>
    </article>
  )
}

function Offered({ recall, current, open }: Props & { recall: Id }) {
  const query = useProvided(recall)
  if (query.isPending) return <Loading />
  if (query.isError) return <Failure error={query.error} retry={() => void query.refetch()} />
  return query.data.map(({ item, changed, adopted, reference }) => {
    const content = (
      <span>
        <strong>{item?.title ?? '内容已删除，或这台电脑上没有副本'}</strong>
        <small>
          {forms[reference.form]}
          {changed ? ' · 已更新，这里显示的是新版本' : ''}
          {adopted === null ? '' : adopted ? ' · 已采用' : ' · 未采用'}
        </small>
      </span>
    )
    if (!item || item.id === current)
      return (
        <div key={reference.id} className="linked">
          {content}
        </div>
      )
    return (
      <button key={reference.id} className="linked" onClick={() => open(item.id)}>
        {content}
        <ChevronRight />
      </button>
    )
  })
}
