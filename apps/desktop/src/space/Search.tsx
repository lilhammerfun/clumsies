import {
  useEffect,
  useImperativeHandle,
  useMemo,
  useRef,
  useState,
  type Ref,
  type RefObject,
} from 'react'
import { useVirtualizer } from '@tanstack/react-virtual'
import { IconCheck, IconCommand, IconFilter, IconSearch, IconX } from '@tabler/icons-react'
import {
  Combobox,
  ComboboxContent,
  ComboboxInput,
  ComboboxItem,
  ComboboxList,
} from '@/components/ui/combobox'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuGroup,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { Button } from '@/components/ui/button'
import { useGraphSearch } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { titleKey } from '../shared/format'
import { fromEntity, fromItem, kindLabel, type Focus } from './model'
import { NodeType } from '../shared/NodeType'
import type { Collection, GraphMatches, Subject } from '../data/contracts'

const filters = {
  search: '全部',
  about_me: '关于我',
  experiences: '来源对话',
  explicit: '明确记录',
  inferred: '推断与归纳',
  pending: '待确认',
  revoked: '已撤销',
} satisfies Partial<Record<Collection, string>>
type ObjectScope = Pick<Subject, 'id' | 'name'>
type Filter = keyof typeof filters | ObjectScope
function filterName(key: Filter) {
  return typeof key === 'string' ? filters[key] : '关于 ' + key.name
}
function filterKey(key: Filter) {
  return typeof key === 'string' ? key : 'entity:' + key.id
}

export interface SearchHandle {
  browse: (filter: keyof typeof filters) => void
}

interface Props {
  ref?: Ref<SearchHandle>
  subject?: ObjectScope
  input: RefObject<HTMLInputElement | null>
  select: (item: Focus) => void
  clear: () => void
}

function options(pages: GraphMatches[] | undefined, filter: Filter, term: string) {
  if (!pages) return []
  const docs = pages.flatMap((page) => page.results.items)
  // The entity endpoint pages by ID. Narrow those pages by text without
  // mixing in similarly named entities from the global search.
  if (typeof filter === 'object') {
    const query = term.toLowerCase()
    return docs
      .filter(
        (item) =>
          !query || [item.title, item.description].some((s) => s.toLowerCase().includes(query)),
      )
      .map((item) => fromItem({ ...item, title: item.description || item.title }))
  }
  const titles = new Set(docs.filter((i) => i.kind === 'knowledge').map((i) => titleKey(i.title)))
  // A conversation and the statement extracted from it often have the same title.
  // Keep the source available through the statement and the conversation filter.
  return pages.flatMap(({ names, results }) => {
    const points = names.items.map(fromEntity)
    const matches = results.items
      .filter(
        (i) => filter !== 'search' || i.kind !== 'experience' || !titles.has(titleKey(i.title)),
      )
      .map(fromItem)
    return [...points.slice(0, 4), ...matches, ...points.slice(4)]
  })
}

export function Search({ ref, subject, input, select, clear }: Props) {
  const anchor = useRef<HTMLDivElement>(null)
  const [list, setList] = useState<HTMLDivElement | null>(null)
  const [text, setText] = useState('')
  const [term, setTerm] = useState('')
  const [filter, setFilter] = useState<Filter>('search')
  const scope = subject ?? (typeof filter === 'object' ? filter : undefined)
  const filterGroups: { label: string; keys: Filter[] }[] = [
    { label: '搜索范围', keys: ['search', 'about_me', ...(scope ? [scope] : []), 'experiences'] },
    { label: '形成方式', keys: ['explicit', 'inferred'] },
    { label: '记忆状态', keys: ['pending', 'revoked'] },
  ]
  const [open, setOpen] = useState(false)
  const [composing, setComposing] = useState(false)
  const waiting = term !== text.trim() || composing
  const result = useGraphSearch(term, filter, open && !waiting)
  const items = useMemo(
    () => (waiting ? [] : options(result.data?.pages, filter, term)),
    [result.data, filter, term, waiting],
  )
  useEffect(() => {
    if (composing) return
    const timer = setTimeout(() => setTerm(text.trim()), 140)
    return () => clearTimeout(timer)
  }, [text, composing])
  // The virtual viewport and the rendered rows share the same CSS size.
  const rowHeight = useMemo(() => {
    const root = list ?? document.documentElement
    return parseFloat(getComputedStyle(root).getPropertyValue('--item-height')) || 32
  }, [list])
  const virtual = useVirtualizer({
    enabled: open && !waiting,
    count: items.length,
    getScrollElement: () => list,
    getItemKey: (i) => items[i].target.id,
    estimateSize: () => rowHeight,
    overscan: 5,
  })
  useEffect(() => {
    if (list) list.scrollTop = 0
  }, [term, filter, list])
  const rows = virtual.getVirtualItems()
  const last = rows[rows.length - 1]?.index ?? -1
  const { hasNextPage, isFetching, isError, fetchNextPage } = result
  useEffect(() => {
    if (open && !waiting && !isError && hasNextPage && !isFetching && last >= items.length - 3)
      void fetchNextPage()
  }, [open, waiting, isError, hasNextPage, isFetching, fetchNextPage, items.length, last])
  useImperativeHandle(
    ref,
    () => ({
      browse(key) {
        setText('')
        setTerm('')
        setFilter(key)
        input.current?.focus()
        setOpen(true)
      },
    }),
    [input],
  )
  function reset() {
    setText('')
    setFilter('search')
    setOpen(false)
    clear()
    input.current?.focus()
  }

  return (
    <div ref={anchor} className="search-box" data-tauri-drag-region="false">
      <IconSearch aria-hidden className="size-[18px]" />
      <Combobox<Focus>
        items={items}
        value={null}
        filter={null}
        autoHighlight
        virtualized
        itemToStringLabel={(i) => i.label}
        itemToStringValue={(i) => i.target.id}
        open={open}
        onOpenChange={setOpen}
        inputValue={text}
        onInputValueChange={(v, e) => {
          if (e.reason === 'input-change') setText(v)
        }}
        onItemHighlighted={(item, e) => {
          if (item && e.reason === 'keyboard')
            virtual.scrollToIndex(items.indexOf(item), { align: 'auto' })
        }}
        onValueChange={(item) => {
          if (item && !composing) {
            setOpen(false)
            select(item)
            input.current?.blur()
          }
        }}
      >
        <ComboboxInput
          ref={input}
          autoFocus
          aria-label="搜索记忆"
          placeholder="搜索记忆"
          maxLength={256}
          autoComplete="off"
          spellCheck={false}
          onCompositionStart={() => setComposing(true)}
          onCompositionEnd={() => setComposing(false)}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.key !== 'Escape') return
            e.stopPropagation()
            if (!open) reset()
          }}
        />
        <ComboboxContent anchor={anchor} className="matches">
          {waiting || result.isPending || (!items.length && hasNextPage && !isError) ? (
            <Loading>搜索中…</Loading>
          ) : result.isError ? (
            <Failure error={result.error} retry={() => void result.refetch()} />
          ) : (
            !items.length && (
              <p className="empty" role="status">
                {text ? '没有匹配的记忆' : '暂无记录'}
              </p>
            )
          )}
          <ComboboxList ref={setList} className="matches-list" aria-label="搜索结果">
            <div className="relative" style={{ height: virtual.getTotalSize() }}>
              {rows.map(({ index, key, start, size }) => {
                const item = items[index]
                return (
                  <ComboboxItem
                    key={key}
                    index={index}
                    value={item}
                    className="absolute inset-x-0 top-0"
                    style={{ transform: 'translateY(' + start + 'px)', height: size }}
                  >
                    <span title={item.label} className="ellipsize">
                      {item.label}
                    </span>
                    {item.target.kind === 'entity' ? (
                      <NodeType label={kindLabel(item)} />
                    ) : (
                      <small>{kindLabel(item)}</small>
                    )}
                  </ComboboxItem>
                )
              })}
            </div>
          </ComboboxList>
          {result.isFetchingNextPage && (
            <span role="status" className="sr-only">
              正在加载更多
            </span>
          )}
        </ComboboxContent>
      </Combobox>
      {text || filter !== 'search' ? (
        <Button
          variant="ghost"
          size="icon-sm"
          aria-label="清除搜索"
          title="清除搜索"
          onClick={reset}
        >
          <IconX />
        </Button>
      ) : (
        <kbd aria-hidden>{navigator.platform.includes('Mac') ? <IconCommand /> : 'Ctrl + '}K</kbd>
      )}
      <DropdownMenu>
        <DropdownMenuTrigger
          render={
            <Button
              variant="ghost"
              size={filter === 'search' ? 'icon-sm' : 'sm'}
              aria-label="筛选记忆"
              title="筛选记忆"
              className={filter === 'search' ? '' : 'max-w-[45%] text-highlight'}
            />
          }
        >
          <IconFilter />
          {filter !== 'search' && <span className="truncate">{filterName(filter)}</span>}
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end" sideOffset={12} className="w-44">
          {filterGroups.map(({ label, keys }) => (
            <DropdownMenuGroup key={label} className="filter-group">
              <DropdownMenuLabel className="filter-label">{label}</DropdownMenuLabel>
              {keys.map((key) => (
                <DropdownMenuItem
                  key={filterKey(key)}
                  aria-current={filterKey(key) === filterKey(filter) ? 'true' : undefined}
                  onClick={() => {
                    if (typeof key === 'object') {
                      setText('')
                      setTerm('')
                    }
                    setFilter(key)
                    requestAnimationFrame(() => {
                      input.current?.focus()
                      setOpen(true)
                    })
                  }}
                >
                  <span className="flex-1 truncate" title={filterName(key)}>
                    {filterName(key)}
                  </span>
                  {filterKey(key) === filterKey(filter) && (
                    <IconCheck className="text-highlight" aria-hidden />
                  )}
                </DropdownMenuItem>
              ))}
            </DropdownMenuGroup>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  )
}
