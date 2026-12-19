import { useLibrary } from '../data/library'
import type { SettingsProps } from './Preferences'
import { Toggle } from './Setting'

export function Privacy({ values, busy, update }: SettingsProps) {
  const { status } = useLibrary()
  return (
    <>
      <Toggle
        label="记录新对话"
        description="关闭后，Clumsies 不再保存新的对话、反馈和检索记录，也会暂停导入、模型提取和自动清理。"
        checked={values.observe}
        disabled={busy}
        change={(observe) => update(observe ? { observe } : { observe, external_analysis: false })}
      />
      <Toggle
        label="允许智能体查找记忆"
        description="你提问时，已接入的应用可以收到相关记忆和对话摘要。"
        checked={values.recall}
        disabled={busy}
        change={(recall) => update(recall ? { recall } : { recall, quote_originals: false })}
      />
      <Toggle
        label="保留对话原文"
        description="关闭后，模型提取和反馈分析会暂停。已经保存的原文会保留。"
        checked={values.keep_originals}
        disabled={busy}
        change={(keep_originals) =>
          update(keep_originals ? { keep_originals } : { keep_originals, external_analysis: false })
        }
      />
      <Toggle
        label="允许智能体引用原话"
        description="只有你询问原话时，Clumsies 才会把这台电脑上保存的相关原文发给已接入的应用。"
        checked={values.quote_originals}
        disabled={busy || !values.recall}
        change={(quote_originals) => update({ quote_originals })}
      />
      {status.system_one && (
        <Toggle
          label="分析对话反馈"
          description={
            !values.observe || !values.keep_originals
              ? '需要开启「记录新对话」和「保留对话原文」。'
              : status.system_one_mode === 'background'
                ? `将新对话的片段发送给 ${status.system_one}，在后台判断你对回答的反馈。手动导入的对话不参与。`
                : `将对话片段发送给 ${status.system_one}，判断你对回答的反馈。包括手动导入的对话。`
          }
          checked={values.external_analysis}
          disabled={
            busy || (!values.external_analysis && (!values.observe || !values.keep_originals))
          }
          change={(external_analysis) => update({ external_analysis })}
        />
      )}
    </>
  )
}
