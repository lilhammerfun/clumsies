import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { Meaning } from '../data/contracts'
import { Edit } from './Edit'

afterEach(cleanup)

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

test('更正结论后，画像和后续做法不再沿用旧要求，手工编辑的标题优先', () => {
  const save = vi.fn()
  render(<Edit initial={initial} busy={false} error={null} close={vi.fn()} save={save} />)
  change('应该记住什么', '比较时先解释')
  expect(screen.getAllByDisplayValue('比较时先解释')).toHaveLength(3)
  change('画像标题', '先解释')
  change('应该记住什么', '先解释各自的优点')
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
  change('应该记住什么', '保留适用条件')
  change('画像标题', '   ')
  fireEvent.click(screen.getByRole('button', { name: '保存更正' }))
  expect(screen.getByRole('alert').textContent).toContain('标题')
  expect(save).not.toHaveBeenCalled()
  expect(screen.getByDisplayValue('对比之前先列约束')).toBeTruthy()
})
