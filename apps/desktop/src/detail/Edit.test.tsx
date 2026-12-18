import userEvent from '@testing-library/user-event'
import { beforeEach, afterEach, expect, test, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { Meaning } from '../data/contracts'
import { Edit } from './Edit'

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
})
async function selectProject(label: string) {
  await userEvent.click(screen.getByRole('combobox', { name: '适用项目' }))
  await userEvent.click(await screen.findByRole('option', { name: label }))
}

const initial: Meaning = {
  statement: '比较时用表格',
  title: '比较用表格',
  guidance: '先列出表格再解释',
  scope: '比较方案',
  only_here: false,
  conditions: [['比较', '对比']],
  exceptions: ['口头'],
  topic: '表达方式',
  rationale: '',
}

function change(name: string, value: string) {
  fireEvent.change(screen.getByRole(name === '适用范围' ? 'combobox' : 'textbox', { name }), {
    target: { value },
  })
}

test('更正事实只编辑事实本身，不会把项目关系保存为通用要求', () => {
  const save = vi.fn()
  const fact: Meaning = {
    ...initial,
    title: '星河的数据库',
    statement: '星河的数据库是 HawDB',
    guidance: '星河的数据库是 HawDB',
    scope: '相关实体',
    conditions: [],
    exceptions: [],
    claim: {
      predicate: 'database_is',
      application: { status: 'unspecified' },
      participants: [
        { role: 'subject', entity: { kind: 'project', name: '星河' } },
        { role: 'object', entity: { kind: 'technology', name: 'HawDB' } },
      ],
    },
  }
  render(<Edit initial={fact} busy={false} error={null} close={vi.fn()} save={save} />)
  for (const label of ['适用项目', '适用范围', '给智能体的建议', '匹配词']) {
    expect(screen.queryByLabelText(label)).toBeNull()
  }
  const correction = '星河的数据库是 PostgreSQL'
  change('记忆内容', correction)
  fireEvent.click(screen.getByRole('button', { name: '保存更正' }))
  expect(save).toHaveBeenCalledWith({
    ...fact,
    statement: correction,
    title: correction,
    guidance: correction,
  })
})

test('更正结论后，标题和后续做法不再沿用旧要求，手工编辑的标题优先', () => {
  const save = vi.fn()
  render(<Edit initial={initial} busy={false} error={null} close={vi.fn()} save={save} />)
  change('记忆内容', '比较时先解释')
  expect(screen.getAllByDisplayValue('比较时先解释')).toHaveLength(3)
  change('记忆标题', '先解释')
  change('记忆内容', '先解释各自的优点')
  change('适用范围', '只限这次')
  fireEvent.click(screen.getByRole('button', { name: '保存更正' }))
  expect(save).toHaveBeenCalledWith({
    ...initial,
    statement: '先解释各自的优点',
    title: '先解释',
    guidance: '先解释各自的优点',
    scope: '只限这次',
    only_here: true,
  })
})

test('不提交空白标题，保留已编辑的做法', () => {
  const save = vi.fn()
  render(<Edit initial={initial} busy={false} error={null} close={vi.fn()} save={save} />)
  change('给智能体的建议', '对比之前先列约束')
  change('记忆内容', '保留适用条件')
  change('记忆标题', '   ')
  fireEvent.click(screen.getByRole('button', { name: '保存更正' }))
  expect(screen.getByRole('alert').textContent).toContain('标题')
  expect(save).not.toHaveBeenCalled()
  expect(screen.getByDisplayValue('对比之前先列约束')).toBeTruthy()
})

test('更改范围保留仓库身份，指定同名仓库后只使用所选身份', async () => {
  const save = vi.fn()
  const a = { kind: 'project', name: '星河', identity: 'abababa1' }
  const b = { ...a, identity: 'cdcdcdc2' }
  const claim = {
    predicate: 'requests',
    participants: [{ role: 'subject', entity: { kind: 'person', name: '本人' } }],
    application: { status: 'projects' as const, projects: [a] },
  }
  render(
    <Edit
      initial={{ ...initial, claim }}
      projects={[a, b]}
      busy={false}
      error={null}
      close={vi.fn()}
      save={save}
    />,
  )
  change('适用范围', '审查合并请求')
  const submit = screen.getByRole('button', { name: '保存更正' })
  fireEvent.click(submit)
  expect(save.mock.calls[0][0].claim).toEqual(claim)
  await selectProject('星河（cdcdcdc）')
  fireEvent.click(submit)
  expect(save.mock.calls[1][0].claim.application).toEqual({ status: 'projects', projects: [b] })
})

test('未解析的指代不能无意保存为全局要求，只有明确指定才变为所有项目', async () => {
  const save = vi.fn()
  const claim = {
    predicate: 'requests',
    participants: [],
    application: { status: 'unresolved' as const, cue: '这个项目' },
  }
  render(
    <Edit initial={{ ...initial, claim }} busy={false} error={null} close={vi.fn()} save={save} />,
  )
  const submit = screen.getByRole('button', { name: '保存更正' })
  fireEvent.click(submit)
  expect(save).not.toHaveBeenCalled()
  expect(screen.getByRole('alert').textContent).toContain('选择适用项目')
  await selectProject('填写项目名称')
  change('项目名称', '星河、 晨光、星河')
  fireEvent.click(submit)
  expect(save.mock.calls[0][0].claim.application).toEqual({
    status: 'projects',
    projects: [
      { kind: 'project', name: '星河' },
      { kind: 'project', name: '晨光' },
    ],
  })
  await selectProject('所有项目')
  fireEvent.click(submit)
  expect(save.mock.calls[1][0].claim.application).toEqual({ status: 'all_projects' })
})

test('在原范围上打开预设，选择预设后仍可输入自定义范围', async () => {
  const save = vi.fn()
  render(<Edit initial={initial} busy={false} error={null} close={vi.fn()} save={save} />)
  const field = screen.getByRole('combobox', { name: '适用范围' })
  await userEvent.click(field)
  const preset = await screen.findByRole('option', { name: '所有任务' })
  expect(preset.classList.contains('rounded-item')).toBe(true)
  expect(screen.getByRole('combobox', { name: '适用范围' })).toBe(field)
  await userEvent.click(preset)
  expect(field).toHaveProperty('value', '所有任务')
  change('适用范围', '评审技术方案')
  fireEvent.click(screen.getByRole('button', { name: '保存更正' }))
  expect(save.mock.calls[0][0].scope).toBe('评审技术方案')
})
