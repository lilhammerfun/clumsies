import { Button } from '@/components/ui/button'
import { useMutation } from '@tanstack/react-query'
import {
  IconCloud,
  IconCpu,
  IconGauge,
  IconPlug,
  IconShieldCheck,
  IconSunMoon,
} from '@tabler/icons-react'
import { useState } from 'react'
import type { Preferences as Values } from '../data/contracts'
import { useLibrary } from '../data/library'
import { CloseButton, Failure, Overlay } from '../shared/controls'
import { Account } from './Account'
import { Access } from './Access'
import { LanguageModel } from './LanguageModel'
import { Recall } from './Recall'
import { Privacy } from './Privacy'
import { Appearance } from './Appearance'

const panels = [
  { id: 'account', label: '账号与同步', Icon: IconCloud },
  { id: 'access', label: '接入与导入', Icon: IconPlug },
  { id: 'model', label: '语言模型', Icon: IconCpu },
  { id: 'recall', label: '检索与保留', Icon: IconGauge },
  { id: 'privacy', label: '记忆权限', Icon: IconShieldCheck },
  { id: 'appearance', label: '外观', Icon: IconSunMoon },
] as const
export type Section = (typeof panels)[number]['id']
export interface SettingsProps {
  values: Values
  update: (patch: Partial<Values>) => void
  busy: boolean
}
export function Preferences({ initial, close }: { initial: Section; close: () => void }) {
  const { api, library, refresh } = useLibrary()
  const [section, setSection] = useState(initial)
  const { version, values } = library.settings
  const save = useMutation({
    mutationFn: (patch: Partial<Values>) =>
      api.request('configure', { version, values: { ...values, ...patch } }),
    onSettled: refresh,
  })
  const props = { values, update: save.mutate, busy: save.isPending }
  return (
    <Overlay variant="preferences" title="设置" close={close} busy={save.isPending}>
      <aside>
        <h2>设置</h2>
        {panels.map(({ id, Icon, label }) => (
          <Button
            variant="item"
            key={id}
            id={'settings-' + id}
            aria-pressed={section === id}
            onClick={() => {
              save.reset()
              setSection(id)
            }}
            disabled={save.isPending}
          >
            <Icon />
            {label}
          </Button>
        ))}
        <small className="scope-note">
          {section === 'appearance' ? '外观设置仅保存在本机' : '仅适用于本机当前账号'}
        </small>
      </aside>
      <section key={section} className="panel" aria-labelledby={'settings-' + section}>
        <div className="panel-close">
          <CloseButton />
        </div>
        {section === 'appearance' && <Appearance />}
        <Failure error={save.error} />
        {section === 'account' && <Account {...props} />}
        {section === 'access' && <Access {...props} />}
        {section === 'model' && <LanguageModel privacy={() => setSection('privacy')} />}
        {section === 'recall' && <Recall {...props} />}
        {section === 'privacy' && <Privacy {...props} />}
      </section>
    </Overlay>
  )
}
