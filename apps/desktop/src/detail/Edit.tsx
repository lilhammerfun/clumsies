import { useState, type FormEvent } from 'react'
import type { Meaning } from '../data/contracts'
import { CloseButton, Failure, Overlay } from '../shared/controls'

function choices(text: string) {
  return Array.from(
    new Set(
      text
        .split(/[,，、\n]/u)
        .map((word) => word.trim())
        .filter(Boolean),
    ),
  )
}
function rules(text: string) {
  return text
    .split('\n')
    .map(choices)
    .filter((group) => group.length > 0)
}

export function Edit({
  initial,
  save,
  close,
  busy,
  error,
}: {
  initial: Meaning
  save: (m: Meaning) => void
  close: () => void
  busy: boolean
  error: unknown
}) {
  const [statement, setStatement] = useState(initial.statement)
  const [guidance, setGuidance] = useState(initial.guidance)
  const [title, setTitle] = useState(initial.title)
  const [changedTitle, setChangedTitle] = useState(false)
  const [changedGuidance, setChangedGuidance] = useState(false)
  const [scope, setScope] = useState(initial.scope)
  const [validation, setValidation] = useState<unknown>()
  const [conditions, setConditions] = useState(
    initial.conditions.map((group) => group.join('、')).join('\n'),
  )
  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    const data = new FormData(e.currentTarget)
    const read = (key: string) => String(data.get(key) ?? '').trim()
    const limits = rules(conditions)
    const exceptions = choices(read('exceptions'))
    const meaning: Meaning = {
      ...initial,
      topic: read('topic'),
      title: title.trim(),
      statement: statement.trim(),
      scope: scope.trim(),
      guidance: guidance.trim(),
      rationale: read('rationale'),
      conditions: limits,
      exceptions,
      only_here:
        scope.trim() === initial.scope
          ? initial.only_here
          : /只限这次|本次|这一次|这次|仅此/.test(scope),
    }
    if (
      [meaning.topic, meaning.title, meaning.statement, meaning.guidance, meaning.scope].some(
        (v) => !v,
      )
    ) {
      setValidation(Error('请填写记忆内容、给智能体的建议、适用范围、主题和画像标题。'))
      return
    }
    if (limits.length > 8 || limits.some((g) => g.length > 16) || exceptions.length > 16) {
      setValidation(Error('最多设置 8 组条件，每组最多 16 个词，例外最多 16 个。'))
      return
    }
    setValidation(undefined)
    save(meaning)
  }
  return (
    <Overlay title="更正记忆" close={close} busy={busy}>
      <div className="between">
        <h2>更正记忆</h2>
        <CloseButton />
      </div>
      <form onSubmit={submit} className="edit-form">
        <label className="field-label">
          应该记住什么
          <textarea
            rows={3}
            autoFocus
            value={statement}
            required
            maxLength={2048}
            onChange={(e) => {
              const value = e.target.value
              if (!changedGuidance)
                setGuidance(value === initial.statement ? initial.guidance : value)
              if (!changedTitle)
                setTitle(
                  value === initial.statement
                    ? initial.title
                    : Array.from(value).slice(0, 80).join(''),
                )
              setStatement(value)
            }}
          />
        </label>
        <label className="field-label">
          给智能体的建议
          <textarea
            rows={2}
            value={guidance}
            onChange={(e) => {
              setGuidance(e.target.value)
              setChangedGuidance(true)
            }}
            required
            maxLength={2048}
          />
        </label>
        <label className="field-label">
          适用范围
          <input
            list="scope-examples"
            value={scope}
            onChange={(e) => setScope(e.target.value)}
            required
            maxLength={300}
          />
          <datalist id="scope-examples">
            <option value="只限这次" />
            <option value="所有任务" />
          </datalist>
        </label>
        <div className="title-edit">
          <label className="field-label">
            主题
            <input name="topic" defaultValue={initial.topic} required maxLength={36} />
          </label>
          <label className="field-label">
            画像标题
            <input
              value={title}
              onChange={(e) => {
                setTitle(e.target.value)
                setChangedTitle(true)
              }}
              required
              maxLength={80}
            />
          </label>
        </div>
        <details className="criteria">
          <summary>匹配条件、例外与理由</summary>
          <label className="field-label">
            匹配词
            <textarea rows={2} value={conditions} onChange={(e) => setConditions(e.target.value)} />
          </label>
          <small>
            每行写一组词，同义词用逗号隔开。问题中需要包含每一组里的至少一个词。更改适用范围后，也请检查这些词是否仍适用。
          </small>
          <label className="field-label">
            遇到这些说法时不沿用
            <textarea name="exceptions" rows={2} defaultValue={initial.exceptions.join('、')} />
          </label>
          <label className="field-label">
            理由
            <textarea name="rationale" rows={2} defaultValue={initial.rationale} maxLength={1024} />
          </label>
        </details>
        <Failure error={validation ?? error} />
        <div className="actions">
          <button className="btn" type="button" disabled={busy} onClick={close}>
            取消
          </button>
          <button className="btn primary" type="submit" disabled={busy}>
            {busy ? '正在保存…' : '保存更正'}
          </button>
        </div>
      </form>
    </Overlay>
  )
}
