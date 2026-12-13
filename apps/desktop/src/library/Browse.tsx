import { useVirtualizer } from '@tanstack/react-virtual'
import { Search } from 'lucide-react'
import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react'
import { useCollection, useLibrary } from '../data/library'
import type { Collection, Id, Item } from '../data/contracts'
import { CloseButton, Empty, Failure, Loading, Overlay } from '../shared/controls'
import { day } from '../shared/format'
import { ImportSession } from './ImportSession'
import { Entry } from './Entry'

const filters = [
  ['memories', '全部'],
  ['inferred', '推断'],
  ['explicit', '你说过'],
  ['revoked', '已撤销'],
] as const

type Open = (id: Id) => void

export function Browse({ experiences, open }: { experiences: boolean; open: Open }) {
  const [filter, setFilter] = useState<Collection>('memories')
  const collection = experiences ? 'experiences' : filter
  return (
    <main className="collection">
      <div className="between">
        <h1>{experiences ? '经历' : '记忆'}</h1>
        {experiences && <ImportSession />}
      </div>
      {!experiences && (
        <div className="filters" role="group" aria-label="筛选记忆">
          {filters.map(([id, title]) => (
            <button key={id} aria-pressed={id === filter} onClick={() => setFilter(id)}>
              {title}
            </button>
          ))}
        </div>
      )}
      <Results key={collection} collection={collection} open={open} />
    </main>
  )
}

export function SearchDialog({ open, close }: { open: Open; close: () => void }) {
  const [query, setQuery] = useState('')
  const [text, setText] = useState('')
  useEffect(() => {
    const id = window.setTimeout(() => setText(query.trim()), 170)
    return () => window.clearTimeout(id)
  }, [query])
  return (
    <Overlay title="搜索记忆和经历" variant="search" close={close}>
      <div className="search-field">
        <Search />
        <input
          aria-label="搜索记忆和经历"
          placeholder="搜索记忆和经历"
          maxLength={240}
          autoComplete="off"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            const first = e.currentTarget
              .closest('.search')
              ?.querySelector<HTMLButtonElement>('.entry')
            if (e.key === 'ArrowDown') first?.focus()
            if (e.key === 'Enter') first?.click()
          }}
        />
        <CloseButton />
      </div>
      {!text && <h3>最近的记忆和经历</h3>}
      {text !== query.trim() ? (
        <Loading />
      ) : (
        <Results key={text} text={text} collection="search" open={open} />
      )}
    </Overlay>
  )
}

const emptyLabels: Record<string, string> = {
  inferred: '暂时没有推断出的偏好',
  explicit: '还没有记录你明确说过的要求',
  revoked: '没有已撤销的记忆',
  experiences: '还没有记录过对话',
  search: '没有找到相关记忆或经历',
}

interface Line {
  item: Item
  label: string | null
  first: boolean
  last: boolean
}
function lines(items: Item[], grouped: boolean): Line[] {
  const today = new Date()
  const labels = items.map((item) => (grouped ? day(item.at, today) : ''))
  return items.map((item, i) => {
    const first = i === 0 || labels[i - 1] !== labels[i]
    return {
      item,
      first,
      last: i === items.length - 1 || labels[i + 1] !== labels[i],
      label: first && grouped ? labels[i] : null,
    }
  })
}

function Results({
  collection,
  open,
  text = '',
}: {
  collection: Collection
  open: Open
  text?: string
}) {
  const container = useRef<HTMLDivElement>(null)
  const result = useCollection(collection, text)
  const { library } = useLibrary()
  const settings = library.settings.values
  const grouped = collection === 'experiences'
  const rows = useMemo(
    () => lines(result.data?.pages.flatMap((page) => page.items) ?? [], grouped),
    [result.data, grouped],
  )
  const virtual = useVirtualizer({
    count: rows.length,
    getScrollElement: () => container.current,
    getItemKey: (i) => rows[i].item.id,
    estimateSize: (i) => (rows[i].label ? 122 : 72),
    overscan: 6,
  })
  const visible = virtual.getVirtualItems()
  const last = visible.at(-1)?.index ?? -1
  const { hasNextPage, isFetching, isError, fetchNextPage } = result
  useEffect(() => {
    if (hasNextPage && !isFetching && !isError && last >= rows.length - 4) void fetchNextPage()
  }, [last, rows.length, isFetching, hasNextPage, fetchNextPage, isError])

  function move(event: KeyboardEvent, index: number) {
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return
    const next = index + (event.key === 'ArrowDown' ? 1 : -1)
    if (next < 0 || next >= rows.length) return
    event.preventDefault()
    virtual.scrollToIndex(next, { align: 'auto' })
    requestAnimationFrame(() =>
      container.current
        ?.querySelector<HTMLButtonElement>('[data-row="' + next + '"] .entry')
        ?.focus({ preventScroll: true }),
    )
  }
  if (result.isPending) return <Loading />
  if (result.isError && !result.isFetchNextPageError)
    return <Failure error={result.error} retry={() => void result.refetch()} />
  if (rows.length === 0)
    return (
      <Empty title={emptyLabels[collection] ?? '还没有记忆'}>
        {text ? (
          <p>试试你当时说过的词。</p>
        ) : (
          ['memories', 'experiences', 'search'].includes(collection) && (
            <p>
              {!settings.observe
                ? '已暂停记录新对话。你可以在「设置 → 记忆权限」中恢复记录。'
                : settings.hosts.length > 0
                  ? '试着在已接入的应用里告诉智能体你希望它记住什么。'
                  : '在「设置 → 接入与导入」里连接应用，或选择一段对话导入。'}
            </p>
          )
        )}
      </Empty>
    )

  return (
    <div ref={container} className="results" aria-label={grouped ? '经历列表' : '记忆列表'}>
      <div style={{ height: virtual.getTotalSize(), position: 'relative' }}>
        {visible.map((line) => {
          const { item, label, first, last } = rows[line.index]
          return (
            <div
              className="virtual-row"
              key={line.key}
              data-row={line.index}
              style={{ transform: 'translateY(' + line.start + 'px)' }}
              onKeyDown={(event) => move(event, line.index)}
            >
              {label && <h3>{label}</h3>}
              <div className={'entry-wrap' + (first ? ' first' : '') + (last ? ' last' : '')}>
                <Entry open={open} item={item} grouped={grouped} />
              </div>
            </div>
          )
        })}
      </div>
      {result.isFetchingNextPage && <Loading />}
      {result.isFetchNextPageError && (
        <Failure error={result.error} retry={() => void fetchNextPage()} />
      )}
      {result.hasNextPage && !result.isFetching && !isError && (
        <button className="more text" onClick={() => void fetchNextPage()}>
          显示更多
        </button>
      )}
    </div>
  )
}
