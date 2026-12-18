import { itemVariants } from '@/components/ui/item'
import { Button } from '@/components/ui/button'
import { projectScope } from '../shared/knowledge'
import { Disclosure, ItemSummary } from '@/components/ui/disclosure'
import type { Id, Item, Recall } from '../data/contracts'
import { useProvided } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { time } from '../shared/format'

interface Props {
  current: Id
  open: (id: Id, kind?: Item['kind']) => void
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
      <small>仅显示本机记录。</small>
      {records.map((record) => (
        <Receipt key={record.id} record={record} {...props} />
      ))}
    </section>
  )
}

function Receipt({ record, ...props }: Props & { record: Recall }) {
  const adoption =
    record.used === null
      ? '应用尚未说明是否采用。'
      : record.used.length === 0
        ? '应用没有采用这些内容。'
        : '应用采用了其中 ' + record.used.length + ' 条。'
  const elapsed = (record.elapsed_us / 1000).toLocaleString('zh-CN', { maximumFractionDigits: 1 })
  return (
    <article className={itemVariants({ variant: 'record', className: 'receipt' })}>
      <small>
        {time(record.at, true)}
        {record.response === 'expand' && ' 根据反馈扩大了检索范围'}
      </small>
      {record.offered.length > 0 ? (
        <p>
          已向智能体提供 {record.offered.length} 条内容。{adoption}
        </p>
      ) : (
        <p>{reasons[record.reason]}。</p>
      )}
      {record.offered.length > 0 && (
        <Disclosure label="查看具体内容">
          <Offered recall={record.id} {...props} />
        </Disclosure>
      )}
      <details className="criteria">
        <ItemSummary>检索用时 {elapsed} 毫秒</ItemSummary>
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
  const mixed =
    query.data.some((i) => i.adopted === true) && query.data.some((i) => i.adopted === false)
  const showForm = query.data.some((i) => i.reference.form !== 'knowledge')
  return query.data.map(({ item, changed, adopted, reference, content }) => (
    <div key={reference.id} className={itemVariants({ variant: 'record', className: 'provided' })}>
      {(showForm || mixed || content?.partial || content?.historical) && (
        <div className="meta">
          {showForm && <span>{forms[reference.form]}</span>}
          {mixed && adopted != null && <span>{adopted ? '已采用' : '未采用'}</span>}
          {content?.partial && <span>片段</span>}
          {content?.historical && reference.form === 'knowledge' && <span>历史版本</span>}
        </div>
      )}
      {content ? (
        <>
          <blockquote dir="auto">{content.text}</blockquote>
          {content.application && content.application.status !== 'unspecified' && (
            <small>
              {content.application.status === 'projects' ? '适用项目 ' : ''}
              {projectScope(content.application, true)}
            </small>
          )}
          {content.only_here ? (
            <small>只限当次对话</small>
          ) : (
            content.scope &&
            !['相关实体', '通用'].includes(content.scope) && <small>{content.scope}</small>
          )}
          {content.conditions.map((group, i) => (
            <small key={i}>需包含“{group.join('”或“')}”</small>
          ))}
          {!!content.exceptions.length && <small>不适用于 {content.exceptions.join('、')}</small>}
          {content.via &&
            query.data.some((x) => x.reference.id === content.via?.id && x.content) && (
              <small>
                关联依据 {query.data.find((x) => x.reference.id === content.via?.id)?.content?.text}
              </small>
            )}
        </>
      ) : (
        <p>{item ? '无法核对当时提供的版本。' : '内容已删除，或本机没有副本。'}</p>
      )}
      {item &&
        (item.id !== current ? (
          <Button
            variant="link"
            size="link"
            onClick={() => (item.kind === 'knowledge' ? open(item.id) : open(item.id, item.kind))}
          >
            {changed ? '查看当前版本' : '查看详情'}
          </Button>
        ) : (
          changed && <small>这条记忆后来有过更新。</small>
        ))}
    </div>
  ))
}
