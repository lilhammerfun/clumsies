import { Input } from '@/components/ui/input'
import { SelectField } from '@/components/ui/select'
import { useState } from 'react'
import type { Entity, ProjectScope } from '../data/contracts'
import { projectLabel, projectScope } from '../shared/knowledge'

function selected(scope: ProjectScope | undefined, projects: Entity[]) {
  if (scope?.status !== 'projects') return scope?.status ?? 'unspecified'
  const [first, second] = scope.projects
  if (!first || second) return 'custom'
  const index = projects.findIndex((p) => p.name === first.name && p.identity === first.identity)
  return index < 0 ? 'custom' : String(index)
}

export function ProjectField({
  initial,
  projects,
}: {
  initial?: ProjectScope
  projects: Entity[]
}) {
  const [value, setValue] = useState(() => selected(initial, projects))
  const names = initial?.status === 'projects' ? initial.projects.map((p) => p.name).join('、') : ''
  const options = [
    ...(initial?.status === 'unresolved'
      ? [{ value: 'unresolved', label: projectScope(initial, true), disabled: true }]
      : []),
    { value: 'unspecified', label: '未指定项目' },
    ...projects.map((p, index) => ({
      value: String(index),
      label: projectLabel(
        p,
        projects.some((other) => other !== p && other.name === p.name),
      ),
    })),
    { value: 'custom', label: '填写项目名称' },
    { value: 'all_projects', label: '所有项目' },
  ]
  return (
    <>
      <SelectField
        name="application"
        label="适用项目"
        options={options}
        value={value}
        onChange={setValue}
      />
      {value === 'custom' && (
        <label className="field-label">
          项目名称
          <Input
            name="names"
            placeholder="多个项目用顿号隔开"
            defaultValue={names}
            maxLength={1024}
            required
          />
        </label>
      )}
      {value === 'all_projects' && <small>任何项目中满足下列条件的任务都可能收到这条要求。</small>}
      {value === 'unspecified' && <small>未指定项目的要求不会自动推广到其他项目。</small>}
    </>
  )
}

export function readProject(
  data: FormData,
  initial: ProjectScope | undefined,
  projects: Entity[],
): ProjectScope | undefined {
  const value = data.get('application')
  if (typeof value !== 'string' && initial?.status !== 'unresolved') return initial
  if (typeof value !== 'string' || value === 'unresolved')
    throw Error('请先选择适用项目，或明确标为未指定。')
  if (value !== 'custom' && value === selected(initial, projects)) return initial
  if (value === 'all_projects' || value === 'unspecified') return { status: value }
  if (value === 'custom') {
    const parts = String(data.get('names') ?? '')
      .split(/[,，、\n]/u)
      .map((s) => s.trim())
      .filter(Boolean)
    if (
      initial?.status === 'projects' &&
      initial.projects.map((p) => p.name).join('、') === parts.join('、')
    )
      return initial
    const result: Entity[] = []
    const unique = new Set<string>()
    for (const name of parts) {
      if (name.match(/[\\/@]/u) || new TextEncoder().encode(name).length > 256) {
        throw Error('请填写项目名称，省略账号、目录和仓库地址。')
      }
      const key = name.normalize('NFKC').toLowerCase()
      if (unique.has(key)) continue
      unique.add(key)
      const matches = projects.filter((p) => p.name.normalize('NFKC').toLowerCase() === key)
      if (matches.length > 1) throw Error('有多个同名项目。请从已有项目中选择对应的仓库。')
      result.push(matches[0] ?? { kind: 'project', name })
    }
    if (!result.length || result.length > 12) throw Error('请填写 1 至 12 个项目名称。')
    return { status: 'projects', projects: result }
  }
  const project = projects[Number(value)]
  if (!project) throw Error('请选择一个已有项目。')
  return { status: 'projects', projects: [project] }
}
