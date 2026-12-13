import { ArrowRight, ChevronRight, History, Plug } from 'lucide-react'
import { useLayoutEffect, useRef, useState } from 'react'
import { useLibrary, usePreview } from '../data/library'
import type { Id, Item } from '../data/contracts'
import { Empty, Failure, Loading } from '../shared/controls'
import { Entry } from './Entry'
import { topicStyle } from './theme'

interface Props {
  open: (id: Id) => void
  navigate: (page: '记忆' | '经历') => void
  settings: (section: 'access' | 'privacy') => void
}

// Give each topic a slot before showing a second preference from the same topic.
// A one-time instruction must never appear as a lasting preference.
export function highlights(items: Item[]) {
  const seen = new Set<string>()
  const distinct: Item[] = []
  const rest: Item[] = []
  for (const item of items) {
    if (item.validity !== 'active' || item.only_here) continue
    if (seen.has(item.topic)) rest.push(item)
    else {
      distinct.push(item)
      seen.add(item.topic)
    }
  }
  return distinct.concat(rest).slice(0, 4)
}

export function Portrait({ open, navigate, settings }: Props) {
  const { library } = useLibrary()
  const portrait = usePreview('portrait', 32)
  const changes = usePreview('activity', 3)
  if (portrait.isPending || changes.isPending) return <Loading />
  if (portrait.isError || changes.isError)
    return (
      <Failure
        error={portrait.error ?? changes.error}
        retry={() => {
          void portrait.refetch()
          void changes.refetch()
        }}
      />
    )
  const pins = highlights(portrait.data.items)
  return (
    <main className="home">
      {pins.length > 0 ? (
        <Profile pins={pins} open={open} />
      ) : (
        <section className="first-run">
          <div className="portrait-art">
            <img src="/portrait.webp" alt="" />
          </div>
          {!library.settings.values.observe ? (
            <>
              <h1>已暂停记录新对话</h1>
              <p>想让 Clumsies 记住新的偏好，请在「记忆权限」中开启「记录新对话」。</p>
              <button className="btn" onClick={() => settings('privacy')}>
                打开记忆权限
              </button>
            </>
          ) : library.experiences ? (
            <>
              <h1>还没有可以沿用的偏好</h1>
              <p>你可以告诉智能体“以后比较方案时，先给我一张对比表”。</p>
              <button className="btn" onClick={() => navigate('经历')}>
                <History />
                查看经历
              </button>
            </>
          ) : library.settings.values.hosts.length > 0 ? (
            <>
              <h1>从下一次对话开始</h1>
              <p>在已接入的应用里告诉智能体你的偏好。也可以导入一段已有对话。</p>
              <button className="btn" onClick={() => settings('access')}>
                接入与导入
              </button>
            </>
          ) : (
            <>
              <h1>让智能体记住你的第一条偏好</h1>
              <p>接入 Codex 或 Claude Code，或者导入一段你和智能体的对话。</p>
              <button className="btn primary" onClick={() => settings('access')}>
                <Plug />
                开始接入
              </button>
            </>
          )}
        </section>
      )}
      {changes.data.items.length > 0 && (
        <section className="recent">
          <div className="between">
            <h2>最近变化</h2>
            <button className="text" onClick={() => navigate('记忆')}>
              全部记忆
              <ArrowRight />
            </button>
          </div>
          <div className="stream">
            {changes.data.items.map((item) => (
              <Entry key={item.id} item={item} open={open} activity />
            ))}
          </div>
        </section>
      )}
      {pins.length > 0 && !changes.data.items.length && <Empty title="暂无最近变化" />}
    </main>
  )
}

const positions = [
  { side: 'left', row: 'top', x: 0.353, y: 0.321 },
  { side: 'right', row: 'bottom', x: 0.67, y: 0.615 },
  { side: 'right', row: 'top', x: 0.635, y: 0.3 },
  { side: 'left', row: 'bottom', x: 0.395, y: 0.64 },
]

function Profile({ pins, open }: { pins: Item[]; open: Props['open'] }) {
  const frame = useRef<HTMLElement>(null)
  const [focused, setFocused] = useState<Id>()
  const [lines, setLines] = useState<{ x: number; y: number; u: number; v: number }[]>([])
  useLayoutEffect(() => {
    const el = frame.current
    if (!el) return
    const image = el.querySelector<HTMLElement>('.portrait-art')!
    const labels = Array.from(el.querySelectorAll<HTMLElement>('.trait'))
    function layout() {
      const stage = el!.getBoundingClientRect()
      const b = image.getBoundingClientRect()
      setLines(
        labels.map((label, i) => {
          const slot = positions[i]
          const size = label.getBoundingClientRect()
          return {
            x: b.left - stage.left + b.width * slot.x,
            y: b.top - stage.top + b.height * slot.y,
            u: (slot.side === 'left' ? size.right + 10 : size.left - 12) - stage.left,
            v: size.top - stage.top + size.height * 0.54,
          }
        }),
      )
    }
    const watcher = new ResizeObserver(layout)
    for (const item of [el, image, ...labels]) watcher.observe(item)
    layout()
    return () => watcher.disconnect()
  }, [pins.length])
  return (
    <section className="profile" aria-label="我的画像" ref={frame}>
      <div className="portrait-art">
        <img src="/portrait.webp" alt="" />
      </div>
      {pins.map((item, index) => {
        const { Icon, style, tone } = topicStyle(item.topic)
        const slot = positions[index]
        const active = focused === item.id
        const line = lines[index]
        return (
          <div key={item.id} style={style}>
            <button
              className={'trait ' + slot.side + ' ' + slot.row}
              onClick={() => open(item.id)}
              onPointerEnter={() => setFocused(item.id)}
              onFocus={() => setFocused(item.id)}
              onBlur={() => setFocused(undefined)}
              onPointerLeave={() => setFocused(undefined)}
              title={item.title}
            >
              <span className="category">
                <Icon />
                {item.topic}
              </span>
              <strong>
                <span>{item.title}</span>
                <ChevronRight />
              </strong>
            </button>
            {line && (
              <>
                <svg aria-hidden className="connector">
                  <path d={curve(line)} opacity={active ? 0.8 : 0.4} fill="none" stroke={tone} />
                  <circle cx={line.u} cy={line.v} r="2" opacity=".5" fill={tone} />
                </svg>
                <button
                  aria-hidden
                  tabIndex={-1}
                  className={active ? 'pin active' : 'pin'}
                  style={{ left: line.x, top: line.y }}
                  onClick={() => open(item.id)}
                  onPointerEnter={() => setFocused(item.id)}
                  onPointerLeave={() => setFocused(undefined)}
                />
              </>
            )}
          </div>
        )
      })}
    </section>
  )
}

function curve({ x, y, u, v }: { x: number; y: number; u: number; v: number }) {
  return ['M', u, v, 'C', u + (x - u) * 0.57, v, x - (x - u) * 0.35, y, x, y].join(' ')
}
