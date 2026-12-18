import { IconPlug } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import type { Section } from '../preferences/Preferences'
import { useLibrary } from '../data/library'
import { Woodcut } from '../shared/Woodcut'
import { ImportSession } from './ImportSession'

export function FirstRun({ settings }: { settings: (tab: Section) => void }) {
  const { library } = useLibrary()
  const { observe, hosts } = library.settings.values
  const connected = hosts.length > 0
  return (
    <main className="first-run">
      <Woodcut />
      <section>
        <h1>{!observe ? '已暂停记录' : connected ? '等待第一段对话' : '添加第一条记忆'}</h1>
        <p>
          {!observe
            ? '开启记录后，Clumsies 会从新对话中学习。'
            : connected
              ? '在已接入的应用中开始新对话，或导入已有会话。'
              : '连接 Codex 或 Claude Code，或导入已有对话。'}
        </p>
        <div className="row">
          <Button size="lg" onClick={() => settings(observe ? 'access' : 'privacy')}>
            <IconPlug />
            {!observe ? '打开记忆权限' : connected ? '接入与导入' : '开始接入'}
          </Button>
          {observe && <ImportSession />}
        </div>
      </section>
    </main>
  )
}
