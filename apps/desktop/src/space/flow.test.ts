import { Path, type PathStyleProps } from '@antv/g'
import { expect, test, vi } from 'vitest'
import { drawSheen, drawSweep, flowHooks, playSheen, playSweep } from './flow'
import { paint, palette } from './visuals'

const colors = {
  cyan: '#72dcfa',
  blue: '#92afff',
  violet: '#c39dff',
  crest: '#baf6ff',
}

function fixture(d = 'M 0 0 L 200 0') {
  const key = new Path({ style: { d, transform: 'translate(-100, -30)' } })
  const layers = new Map<string, Path>()
  const cancel = vi.fn()
  function upsert(name: string, style: PathStyleProps | false) {
    if (!style) {
      const layer = layers.get(name)
      if (layer) flowHooks.beforeDestroy(layer)
      layers.delete(name)
      return
    }
    const path = new Path({ style })
    // A detached path has geometry but no canvas timeline.
    const animation = { cancel } as unknown as NonNullable<ReturnType<Path['animate']>>
    vi.spyOn(path, 'animate').mockReturnValue(animation)
    vi.spyOn(path, 'getAnimations').mockReturnValue([animation])
    layers.set(name, path)
  }
  return { key, layers, cancel, upsert, get: (id: string) => layers.get(id) }
}

test('a sweep travels once from the source to beyond the arrow, then goes dark', () => {
  const { key, layers, upsert, get } = fixture()
  drawSweep(key, colors, upsert)
  playSweep(get)
  playSweep(get)
  expect(layers.size).toBeGreaterThan(1)
  const ends = []
  for (const layer of layers.values()) {
    expect(layer.attributes.pointerEvents).toBe('none')
    expect(layer.animate).toHaveBeenCalledTimes(1)
    const [frames, options] = vi.mocked(layer.animate).mock.calls[0]
    if (!Array.isArray(frames)) throw new Error('Missing sweep keyframes')
    expect(options).not.toHaveProperty('iterations', Infinity)
    const [span] = layer.attributes.lineDash as number[]
    expect(frames[0]).toMatchObject({ lineDashOffset: span, strokeOpacity: 0 })
    expect(frames.at(-1)?.strokeOpacity).toBe(0)
    const distance = span - Number(frames.at(-1)?.lineDashOffset)
    expect(distance).toBeGreaterThanOrEqual(key.getTotalLength() + span)
    expect(span - Number(frames.at(-2)?.lineDashOffset)).toBeCloseTo(key.getTotalLength())
    ends.push(distance)
  }
  expect(new Set(ends).size).toBe(1)
})

test('selection changes remove all moving layers, and a collapsed path never flashes', () => {
  const { key, layers, cancel, upsert, get } = fixture('M 0 0 Q 50 60 100 0')
  drawSweep(key, colors, upsert)
  playSweep(get)
  const count = layers.size
  expect(count).toBeGreaterThan(0)
  drawSweep(key, false, upsert)
  expect(layers.size).toBe(0)
  expect(cancel).toHaveBeenCalledTimes(count)
  drawSweep(new Path({ style: { d: 'M 0 0 L 1 0' } }), colors, upsert)
  expect(layers.size).toBe(0)
})

test('a focused node changes color across the whole contour without moving a dash', () => {
  const { key, layers, upsert, get } = fixture()
  drawSheen(key, colors, upsert)
  playSheen(get)
  expect(layers.size).toBeGreaterThan(0)
  for (const layer of layers.values()) {
    expect(layer.attributes.transform).toEqual(key.attributes.transform)
    expect(layer.attributes.stroke).toMatch(/^linear-gradient/)
    const [frames, options] = vi.mocked(layer.animate).mock.calls[0]
    if (!Array.isArray(frames)) throw new Error('Missing sheen keyframes')
    expect(options).not.toHaveProperty('iterations', Infinity)
    expect(frames[0]).toMatchObject({ offset: 0, strokeOpacity: 0 })
    expect(frames.at(-1)).toMatchObject({ offset: 1, strokeOpacity: 0 })
    expect(frames.some((frame) => Number(frame.strokeOpacity) > 0)).toBe(true)
    expect(frames.every((frame) => frame.lineDashOffset == null)).toBe(true)
  }
})

test('reduced motion keeps the same static selection colors without any animated layer', () => {
  const theme = { ...palette(), flow: colors }
  const still = paint(theme, false)
  const animated = paint(theme)
  for (const type of ['node', 'edge'] as const) {
    expect(animated[type]?.state?.pulse).toMatchObject({ flow: colors })
    expect(still[type]?.state?.pulse).toEqual({ flow: false })
    for (const [name, state] of Object.entries(animated[type]!.state!)) {
      if (name !== 'pulse') expect(state).not.toHaveProperty('flow')
    }
  }
})
