import { expect, test } from 'vitest'
import type { Item } from '../data/contracts'
import { highlights } from './Portrait'

function memory(id: string, topic: string, changes: Partial<Item> = {}): Item {
  return {
    id,
    version: 'v1',
    at: 1,
    kind: 'knowledge',
    topic,
    title: id,
    description: '',
    previous: null,
    scope: null,
    only_here: false,
    protected: false,
    support: 1,
    origin: 'explicit',
    validity: 'active',
    ...changes,
  }
}

test('画像只显示可以在以后沿用的记忆，优先展示不同主题', () => {
  const items = [
    memory('撤销', '身份', { validity: 'revoked' }),
    memory('仅此一次', '沟通', { only_here: true }),
    memory('推断中', '沟通', { validity: 'candidate' }),
    memory('有分歧', '习惯', { validity: 'needs_clarification' }),
    memory('先给结论', '表达'),
    memory('用中文', '表达'),
    memory('先看测试', '工作'),
    memory('关注成本', '决策'),
    memory('先给例子', '学习'),
    memory('再解释', '学习'),
  ]
  expect(highlights(items).map((i) => i.id)).toEqual([
    '先给结论',
    '先看测试',
    '关注成本',
    '先给例子',
  ])
  expect(highlights(items.slice(0, 7)).map((i) => i.id)).toEqual(['先给结论', '先看测试', '用中文'])
})
