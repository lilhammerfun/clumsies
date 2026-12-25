import { Path, type PathStyleProps } from '@antv/g'
import { expect, test, vi } from 'vitest'
import { drawSweep, flowHooks, playSweep } from './flow'
import { paint, palette } from './visuals'

const colors = { active: '#3154be', light: '#006e83' }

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

test('only the selected node gets a border light and only the current link gets an accent', () => {
  const theme = {
    ...palette(),
    surface: '#ffffff',
    active: colors.active,
  }
  const { node, edge } = paint(theme)
  expect(node?.style).toMatchObject({ nodeLight: false, fill: theme.surface })
  expect(node?.state?.selected).toMatchObject({
    nodeLight: true,
    fill: theme.surface,
    stroke: theme.active,
    lineWidth: 2,
  })
  expect(edge?.style).toMatchObject({
    lineDash: [5, 5],
    startArrowType: 'circle',
    endArrowType: 'triangle',
  })
  expect(edge?.state?.selected).toMatchObject({
    stroke: theme.active,
    lineWidth: 1.5,
  })
})

test('reduced motion keeps the static outline and active link without animated layers', () => {
  const theme = { ...palette(), flow: colors }
  const still = paint(theme, false)
  const animated = paint(theme)
  expect(still.node?.state?.selected).toMatchObject({ nodeLight: false, stroke: theme.active })
  expect(still.edge?.state?.selected).toEqual(animated.edge?.state?.selected)
  expect(animated.edge?.state?.pulse).toEqual({ flow: colors })
  expect(still.edge?.state?.pulse).toEqual({ flow: false })
})
