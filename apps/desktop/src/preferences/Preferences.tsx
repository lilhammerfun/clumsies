import { useMutation } from '@tanstack/react-query'
import { Cloud, Gauge, Plug, ShieldCheck } from 'lucide-react'
import { useState } from 'react'
import type { Preferences as Values } from '../data/contracts'
import { useLibrary } from '../data/library'
import { CloseButton, Failure, Overlay } from '../shared/controls'
import { Account } from './Account'
import { Access } from './Access'
import { Recall } from './Recall'
import { Privacy } from './Privacy'

const panels = [
  { id: 'account', label: '账号与同步', Icon: Cloud },
  { id: 'access', label: '接入与导入', Icon: Plug },
  { id: 'recall', label: '检索与保留', Icon: Gauge },
  { id: 'privacy', label: '记忆权限', Icon: ShieldCheck },
] as const
export type Section = (typeof panels)[number]['id']
export interface SettingsProps {
  values: Values
  update: (patch: Partial<Values>) => void
  busy: boolean
}
export function Preferences({
  initial,
  close,
  signedOut,
}: {
  initial: Section
  close: () => void
  signedOut: (remote: boolean) => void
}) {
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
          <button
            key={id}
            aria-pressed={section === id}
            onClick={() => {
              save.reset()
              setSection(id)
            }}
            disabled={save.isPending}
          >
            <Icon />
            {label}
          </button>
        ))}
      </aside>
      <section className="panel">
        <div className="between">
          <h2>{panels.find((tab) => tab.id === section)?.label}</h2>
          <CloseButton />
        </div>
        <p className="caption">设置仅对这台电脑上的当前账号生效</p>
        <Failure error={save.error} />
        {section === 'account' && <Account {...props} signedOut={signedOut} />}
        {section === 'access' && <Access {...props} />}
        {section === 'recall' && <Recall {...props} />}
        {section === 'privacy' && <Privacy {...props} />}
      </section>
    </Overlay>
  )
}
