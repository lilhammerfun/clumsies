import { IconCheck } from '@tabler/icons-react'
import { useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { useGraphSearch, useLibrary } from '../data/library'
import { HostPicker } from '../preferences/Access'
import { ExtractionProgress, HistoryDialog } from '../preferences/LanguageModel'
import { ModelDialog } from '../preferences/ModelDialog'
import type { Section } from '../preferences/Preferences'
import { hostName } from '../shared/format'
import { ImportSession } from './ImportSession'

type Browse = (filter: 'experiences' | 'pending' | 'search') => void

function ReviewMemories({ browse }: { browse: Browse }) {
  const query = useGraphSearch('', 'pending', true)
  const pending = !!query.data?.pages[0]?.results.items.length
  return (
    <Button variant="ghost" size="sm" onClick={() => browse(pending ? 'pending' : 'search')}>
      {pending ? '查看待确认的记忆' : '查看记忆'}
    </Button>
  )
}

function Step({
  done,
  number,
  label,
  detail,
  children,
}: {
  done: boolean
  number: number
  label: string
  detail: string
  children: ReactNode
}) {
  return (
    <li className="setup-step">
      <span className="setup-number rounded-full" data-done={done} aria-hidden>
        {done ? <IconCheck size={14} /> : number}
      </span>
      <div className="setup-text">
        <h2>
          {label}
          {done && <span className="sr-only">，已完成</span>}
        </h2>
        <p>{detail}</p>
      </div>
      {children}
    </li>
  )
}

export function FirstRun({
  settings,
  browse,
}: {
  settings: (tab: Section) => void
  browse: Browse
}) {
  const { library, status } = useLibrary()
  const [dialog, open] = useState<'connect' | 'history'>()
  const { observe, keep_originals, hosts } = library.settings.values
  const sources = library.installed_hosts ?? hosts
  const connected = sources.length > 0
  const recorded = library.experiences > 0
  const model = status.model
  const enabled = !!model?.connected
  const ready = connected && enabled && observe && keep_originals
  const waiting = ready && !(model.pending || model.failed)
  return (
    <main className="first-run">
      <section className="setup-card rounded-dialog" aria-labelledby="setup-title">
        <h1 id="setup-title">{ready ? '记忆空间' : '设置记忆空间'}</h1>
        <ol>
          <Step
            number={1}
            done={connected}
            label="接入智能体"
            detail={
              connected
                ? sources.map(hostName).join('、')
                : hosts.length
                  ? '本机接入配置已失效'
                  : '选择你使用的应用'
            }
          >
            {connected ? (
              <Button size="sm" variant="ghost" onClick={() => settings('access')}>
                管理接入
              </Button>
            ) : (
              <HostPicker />
            )}
          </Step>
          <Step
            number={2}
            done={enabled}
            label="连接语言模型"
            detail={
              !observe
                ? '对话记录已暂停'
                : !keep_originals
                  ? '需要保留对话原文'
                  : enabled
                    ? model.model
                    : model
                      ? `${model.model} 尚未启用`
                      : '从对话中提取对象和关系'
            }
          >
            {!observe || !keep_originals ? (
              <Button size="sm" onClick={() => settings('privacy')}>
                打开记忆权限
              </Button>
            ) : enabled ? (
              <Button size="sm" variant="ghost" onClick={() => settings('model')}>
                管理模型
              </Button>
            ) : (
              <Button
                size="sm"
                variant={connected ? 'default' : 'outline'}
                onClick={() => open('connect')}
              >
                连接模型
              </Button>
            )}
          </Step>
        </ol>
        <ExtractionProgress />
        {waiting && (
          <div className="setup-wait between">
            <span role="status">
              {recorded
                ? '已确认的关系会显示在图谱上。'
                : `在 ${hostName(sources[0])} 中开始一段新对话。`}
            </span>
            {recorded && (
              <Button size="link" variant="link" onClick={() => open('history')}>
                处理已有对话
              </Button>
            )}
          </div>
        )}
        {(recorded || observe || library.memories > 0) && (
          <footer>
            {recorded && (
              <Button
                variant="ghost"
                size="sm"
                aria-label="查看对话"
                onClick={() => browse('experiences')}
              >
                查看 {library.experiences} 段对话
              </Button>
            )}
            {library.memories > 0 && <ReviewMemories browse={browse} />}
            {observe && <ImportSession compact />}
          </footer>
        )}
      </section>
      {dialog === 'connect' && <ModelDialog close={() => open(undefined)} />}
      {dialog === 'history' && <HistoryDialog close={() => open(undefined)} />}
    </main>
  )
}
