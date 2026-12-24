import { itemVariants } from '@/components/ui/item'
import { Autocomplete } from '@base-ui/react/autocomplete'
import { ComboboxContent } from '@/components/ui/combobox'
import { ItemSummary } from '@/components/ui/disclosure'
import { Textarea } from '@/components/ui/textarea'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { useId, useState, type FormEvent, type ReactNode, useRef } from 'react'
import { descriptive } from '../shared/knowledge'
import { ProjectField, readProject } from './ProjectField'
import type { Entity, Meaning } from '../data/contracts'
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
  evidence,
  projects = [],
  save,
  close,
  busy,
  error,
}: {
  initial: Meaning
  evidence?: ReactNode
  projects?: Entity[]
  save: (m: Meaning) => void
  close: () => void
  busy: boolean
  error: unknown
}) {
  const scopeId = useId()
  const scopeInput = useRef<HTMLInputElement>(null)
  const fact = descriptive(initial.claim)
  const [statement, setStatement] = useState(initial.statement)
  const [guidance, setGuidance] = useState(initial.guidance)
  const [title, setTitle] = useState(initial.title)
  const [changedTitle, setChangedTitle] = useState(false)
  const [changedGuidance, setChangedGuidance] = useState(false)
  const [scope, setScope] = useState(initial.scope)
  const [validation, setValidation] = useState<unknown>()
  const [advanced, setAdvanced] = useState(false)
  const [conditions, setConditions] = useState(
    initial.conditions.map((group) => group.join('、')).join('\n'),
  )
  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    const data = new FormData(e.currentTarget)
    const read = (key: string) => String(data.get(key) ?? '').trim()
    const limits = fact ? initial.conditions : rules(conditions)
    const exceptions = fact ? initial.exceptions : choices(read('exceptions'))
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
      if (!meaning.title || !meaning.topic) setAdvanced(true)
      setValidation(Error(fact ? '请补全记忆内容和标题。' : '请补全记忆内容、标题和适用范围。'))
      return
    }
    if (limits.length > 8 || limits.some((g) => g.length > 16) || exceptions.length > 16) {
      setValidation(Error('最多设置 8 组条件，每组最多 16 个词，例外最多 16 个。'))
      return
    }
    if (!fact) {
      try {
        const application = readProject(data, initial.claim?.application, projects)
        if (application) {
          meaning.claim = initial.claim
            ? { ...initial.claim, application }
            : {
                predicate: 'requests',
                participants: [{ role: 'subject', entity: { kind: 'person', name: '本人' } }],
                application,
              }
        }
      } catch (err) {
        setValidation(err)
        return
      }
    } else {
      meaning.guidance = meaning.statement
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
      {evidence}
      <form onSubmit={submit} className="edit-form">
        <label className="field-label">
          记忆内容
          <Textarea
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
        {!fact && (
          <label className="field-label">
            给智能体的建议
            <Textarea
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
        )}
        {fact ? (
          <small>保存后会重新识别名称和关系。对话原文保持不变。</small>
        ) : (
          <ProjectField initial={initial.claim?.application} projects={projects} />
        )}
        {!fact && (
          <div className="field-label">
            <label id={scopeId + '-label'} htmlFor={scopeId}>
              适用范围
            </label>
            <Autocomplete.Root
              mode="none"
              items={['只限这次', '所有任务']}
              value={scope}
              onValueChange={setScope}
              openOnInputClick
            >
              <Autocomplete.Input
                id={scopeId}
                aria-labelledby={scopeId + '-label'}
                render={<Input />}
                ref={scopeInput}
                required
                maxLength={300}
              />
              <ComboboxContent anchor={scopeInput}>
                <Autocomplete.List>
                  {(value: string) => (
                    <Autocomplete.Item
                      key={value}
                      value={value}
                      className={itemVariants({ variant: 'option' })}
                    >
                      {value}
                    </Autocomplete.Item>
                  )}
                </Autocomplete.List>
              </ComboboxContent>
            </Autocomplete.Root>
          </div>
        )}
        <details
          className="criteria"
          open={advanced}
          onToggle={(e) => setAdvanced(e.currentTarget.open)}
          onInvalidCapture={() => setAdvanced(true)}
        >
          <ItemSummary>{fact ? '标题、主题与理由' : '标题、匹配条件与例外'}</ItemSummary>
          <div className="title-edit">
            <label className="field-label">
              主题
              <Input name="topic" defaultValue={initial.topic} required maxLength={36} />
            </label>
            <label className="field-label">
              记忆标题
              <Input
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
          {!fact && (
            <>
              <label className="field-label">
                匹配词
                <Textarea
                  rows={2}
                  value={conditions}
                  onChange={(e) => setConditions(e.target.value)}
                />
              </label>
              <small>
                每行写一组词，同义词用逗号隔开。问题中需要包含每一组里的至少一个词。更改适用范围后，也请检查这些词是否仍适用。
              </small>
              <label className="field-label">
                遇到这些说法时不沿用
                <Textarea name="exceptions" rows={2} defaultValue={initial.exceptions.join('、')} />
              </label>
            </>
          )}
          <label className="field-label">
            理由
            <Textarea name="rationale" rows={2} defaultValue={initial.rationale} maxLength={1024} />
          </label>
        </details>
        <Failure error={validation ?? error} />
        <div className="actions">
          <Button variant="outline" type="button" disabled={busy} onClick={close}>
            取消
          </Button>
          <Button variant="default" type="submit" disabled={busy}>
            {busy ? '正在保存…' : '保存更正'}
          </Button>
        </div>
      </form>
    </Overlay>
  )
}
