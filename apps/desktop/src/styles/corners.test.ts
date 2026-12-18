// @vitest-environment node
import { createRequire } from 'node:module'
import postcss from 'postcss'
import tailwind from 'tailwindcss'
import { expect, test } from 'vitest'

const config = createRequire(import.meta.url)('../../tailwind.config.cjs')

// Compile the shared classes, including shadcn's default menu item class.
// jsdom alone cannot tell a regular border-radius from a WebKit curve.
test('panel borders and item highlights follow their own contours in both themes', async () => {
  const content = [
    { raw: 'rounded-dialog rounded-item rounded-md rounded-full', extension: 'html' },
  ]
  const { root } = await postcss([tailwind({ ...config, content })]).process(
    '@tailwind base; @tailwind utilities;',
    { from: undefined },
  )
  function values(selector: string, property: string) {
    const matches: string[] = []
    root.walkRules(selector, (rule) => {
      rule.walkDecls(property, ({ value }) => {
        matches.push(value)
      })
    })
    return matches
  }
  for (const selector of ['.rounded-item', '.rounded-md']) {
    expect(values(selector, 'border-radius')).toContain('var(--radius-item)')
    expect(values(selector, 'corner-shape')).toContain('var(--corner-shape)')
    expect(values(selector, '-webkit-mask-box-image')).toContain('var(--mask-item)')
  }
  expect(values('.rounded-dialog', 'border-radius')).toContain('var(--radius-dialog)')
  expect(values('.rounded-dialog', 'corner-shape')).toContain('var(--corner-shape)')
  expect(values('.rounded-dialog', '-webkit-mask-box-image')).toContain('var(--mask-dialog)')
  for (const [surface, color] of [
    ['item', 'ring'],
    ['dialog', 'border'],
  ]) {
    const [mask] = values(':root', '--mask-' + surface)
    const path = decodeURIComponent(mask).match(/<path d="([^"]+)"/)?.[1]
    expect(path).toContain(' c ')
    const token = '--curve-' + surface + '-' + color
    const [dark] = values(':root', token)
    const [light] = values(":root[data-theme='light']", token)
    expect(dark).not.toBe(light)
    for (const stroke of [dark, light]) {
      expect(decodeURIComponent(stroke)).toContain(`d="${path}" fill="none" stroke="#`)
    }
  }
  expect(values('.rounded-full', 'corner-shape')).toEqual([])
  expect(values('.rounded-full', '-webkit-mask-box-image')).toEqual([])
})
