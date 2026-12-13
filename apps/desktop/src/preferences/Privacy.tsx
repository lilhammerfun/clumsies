import { useLibrary } from '../data/library'
import type { SettingsProps } from './Preferences'
import { Toggle } from './Setting'

export function Privacy({ values, busy, update }: SettingsProps) {
  const { status } = useLibrary()
  const services = [
    status.system_one && 'SystemOne（' + status.system_one + '）',
    status.extractor && '记忆提取服务（' + status.extractor + '）',
  ]
    .filter(Boolean)
    .join(' 和 ')
  return (
    <>
      <Toggle
        label="记录新对话"
        description="关闭后，Clumsies 不再保存新的对话、反馈和检索记录，也会暂停导入和自动清理。"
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
        description="关闭后，新对话仍可生成记忆和摘要。已经保存的原文会保留。"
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
      <Toggle
        label="允许外部服务分析对话"
        description={
          !services
            ? '尚未配置外部服务。Clumsies 会在这台电脑上提取记忆、识别反馈。'
            : !values.observe || !values.keep_originals
              ? '请先开启「记录新对话」和「保留对话原文」。'
              : '开启后，相关对话片段会发送给 ' + services + '。'
        }
        checked={values.external_analysis}
        disabled={
          busy ||
          (!values.external_analysis && (!services || !values.observe || !values.keep_originals))
        }
        change={(external_analysis) => update({ external_analysis })}
      />
    </>
  )
}
