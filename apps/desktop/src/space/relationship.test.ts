import { expect, test } from 'vitest'
import { relationshipPath } from './relationship'

const project = { x: 10, y: 50, halfWidth: 50, halfHeight: 20 }
const tech = { x: 220, y: 130, halfWidth: 38, halfHeight: 16 }

test('a relationship leaves and enters the horizontal centers with two units of clearance', () => {
  expect(relationshipPath(project, tech)).toEqual([
    ['M', 62, 50],
    ['C', 121, 50, 121, 130, 180, 130],
  ])
  expect(relationshipPath(tech, project)).toEqual([
    ['M', 180, 130],
    ['C', 121, 130, 121, 50, 62, 50],
  ])
})

test('stacked nodes connect vertically and keep the arrow on the target', () => {
  const below = { ...tech, x: 26 }
  expect(relationshipPath(project, below)).toEqual([
    ['M', 10, 72],
    ['C', 10, 92, 26, 92, 26, 112],
  ])
  expect(relationshipPath(below, project)).toEqual([
    ['M', 26, 112],
    ['C', 26, 92, 10, 92, 10, 72],
  ])
})

test('a short gap keeps the controls between the endpoints without overshooting', () => {
  expect(relationshipPath(project, { ...tech, x: 104, y: 50 })).toEqual([
    ['M', 62, 50],
    ['C', 63, 50, 63, 50, 64, 50],
  ])
})

test('dragging the nodes into contact routes the arrow around them', () => {
  const beside = relationshipPath(project, { ...tech, x: 98, y: 50 })
  expect(beside[0]).toEqual(['M', 10, 72])
  expect(beside[1][2]).toBeGreaterThan(72)
  expect(beside[1].slice(-2)).toEqual([98, 68])
  const below = relationshipPath(project, { ...tech, x: 10, y: 86 })
  expect(below[0]).toEqual(['M', 62, 50])
  expect(below[1][1]).toBeGreaterThan(62)
  expect(below[1].slice(-2)).toEqual([50, 86])
})
