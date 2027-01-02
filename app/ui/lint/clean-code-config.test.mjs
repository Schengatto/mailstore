import { fileURLToPath } from 'node:url'
import { ESLint } from 'eslint'
import { describe, expect, it } from 'vitest'
import { buildCleanCodeConfig } from './clean-code-config.mjs'

const uiDirectory = fileURLToPath(new URL('..', import.meta.url))

const defaultSettings = {
  maxLines: 180,
  maxLinesPerFunction: 40,
  complexity: 10,
  maxDepth: 3,
  maxParams: 4,
  debt: [],
  commentAllowlist: [],
}

async function lintRuleIds(code, filePath = 'src/Fixture.tsx', settings = defaultSettings) {
  const eslint = new ESLint({
    cwd: uiDirectory,
    overrideConfigFile: true,
    overrideConfig: buildCleanCodeConfig(settings),
  })
  const [result] = await eslint.lintText(code, { filePath })
  return result.messages.map((message) => message.ruleId)
}

function statements(count) {
  return Array.from({ length: count }, (_, index) => `export const value${index} = ${index}`)
}

function functionWithBodyLines(bodyLineCount) {
  const body = Array.from({ length: bodyLineCount }, (_, index) => `  total += ${index}`)
  return ['export function sum() {', '  let total = 0', ...body, '  return total', '}'].join('\n')
}

function functionWithIfs(ifCount) {
  const branches = Array.from(
    { length: ifCount },
    (_, index) => `  if (input === ${index}) return ${index}`,
  )
  return ['export function pick(input: number) {', ...branches, '  return -1', '}'].join('\n')
}

function nestedIfs(depth) {
  const openings = Array.from(
    { length: depth },
    (_, level) => `${'  '.repeat(level + 1)}if (flag) {`,
  )
  const closings = Array.from({ length: depth }, (_, level) => `${'  '.repeat(depth - level)}}`)
  return ['export function nest(flag: boolean) {', ...openings, ...closings, '}'].join('\n')
}

describe('clean-code ESLint config', () => {
  it('reports a file with 181 code lines', async () => {
    expect(await lintRuleIds(statements(181).join('\n'))).toContain('max-lines')
  })

  it('accepts a file with exactly 180 code lines', async () => {
    expect(await lintRuleIds(statements(180).join('\n'))).not.toContain('max-lines')
  })

  it('does not count blank lines toward the file limit', async () => {
    expect(await lintRuleIds(statements(180).join('\n\n'))).not.toContain('max-lines')
  })

  it('reports a function with 41 lines', async () => {
    expect(await lintRuleIds(functionWithBodyLines(37))).toContain('max-lines-per-function')
  })

  it('accepts a function with 40 lines', async () => {
    expect(await lintRuleIds(functionWithBodyLines(36))).not.toContain('max-lines-per-function')
  })

  it('reports complexity 11', async () => {
    expect(await lintRuleIds(functionWithIfs(10))).toContain('complexity')
  })

  it('accepts complexity 10', async () => {
    expect(await lintRuleIds(functionWithIfs(9))).not.toContain('complexity')
  })

  it('reports nesting depth 4', async () => {
    expect(await lintRuleIds(nestedIfs(4))).toContain('max-depth')
  })

  it('accepts nesting depth 3', async () => {
    expect(await lintRuleIds(nestedIfs(3))).not.toContain('max-depth')
  })

  it('reports 5 parameters', async () => {
    const code = 'export const add = (a: number, b: number, c: number, d: number, e: number) => a'
    expect(await lintRuleIds(code)).toContain('max-params')
  })

  it('accepts 4 parameters', async () => {
    const code = 'export const add = (a: number, b: number, c: number, d: number) => a'
    expect(await lintRuleIds(code)).not.toContain('max-params')
  })

  it('reports line, block, JSDoc and eslint-disable comments', async () => {
    const code = [
      '// a',
      '/* b */',
      '/** c */',
      '// eslint-disable-next-line no-console',
      'export const value = 1',
    ].join('\n')
    const ruleIds = await lintRuleIds(code)
    expect(ruleIds.filter((ruleId) => ruleId === 'clean-code/no-comments')).toHaveLength(4)
  })

  it('reports a block eslint-disable directive instead of honouring it', async () => {
    const ruleIds = await lintRuleIds('/* eslint-disable */\nexport const value = 1')
    expect(ruleIds).toContain('clean-code/no-comments')
  })

  it('reports a trailing eslint-disable-line directive instead of honouring it', async () => {
    const ruleIds = await lintRuleIds('export const value = 1 // eslint-disable-line')
    expect(ruleIds).toContain('clean-code/no-comments')
  })

  it('ignores // inside strings and template literals', async () => {
    const code = "export const url = 'https://x.dev'\nexport const joined = `a//b`"
    expect(await lintRuleIds(code)).not.toContain('clean-code/no-comments')
  })

  it.each([
    ['text node', 'export const view = <p>Hello</p>'],
    ['string expression', "export const view = <p>{'Hello'}</p>"],
    ['alt attribute', 'export const view = <img alt="Logo" />'],
    ['template literal child', 'export const view = <p>{`Hello ${name}`}</p>'],
    ['template literal in fragment', 'export const view = <>{`Hello ${name}`}</>'],
    ['template literal in alt', 'export const view = <img alt={`Logo ${name}`} />'],
    ['template literal in title', 'export const view = <a title={`Go ${name}`} />'],
    ['template literal in placeholder', 'export const view = <input placeholder={`Type ${n}`} />'],
    ['template literal in aria-label', 'export const view = <a aria-label={`Open ${n}`} />'],
    ['ternary string branch', "export const view = <p>{ok ? 'Yes' : t('no')}</p>"],
    ['ternary alternate branch', "export const view = <p>{ok ? t('yes') : 'No'}</p>"],
    ['ternary template branch', "export const view = <p>{ok ? `Hi ${n}` : t('no')}</p>"],
    ['and string branch', "export const view = <p>{ok && 'Saved'}</p>"],
    ['or string branch', "export const view = <p>{label || 'Untitled'}</p>"],
    ['and template branch', 'export const view = <p>{ok && `Saved ${n}`}</p>'],
    ['ternary in title', "export const view = <a title={ok ? 'Open' : t('x')} />"],
    ['and in aria-label', "export const view = <a aria-label={ok && 'Open'} />"],
  ])('reports literal text in JSX: %s', async (_, code) => {
    expect(await lintRuleIds(code)).toContain('no-restricted-syntax')
  })

  it.each([
    ['translated text', "export const view = <p>{t('greeting')}</p>"],
    ['whitespace only', 'export const view = <p> </p>'],
    ['template literal in className', 'export const view = <p className={`row ${state}`} />'],
    ['template literal in key', 'export const view = <p key={`row-${id}`} />'],
    ['template literal without letters', 'export const view = <p>{`${count}`}</p>'],
    ['template literal with only symbols', 'export const view = <p>{`${a} / ${b}`}</p>'],
    ['ternary strings in className', "export const view = <p className={ok ? 'on' : 'off'} />"],
    ['and template in className', 'export const view = <p className={ok && `on ${s}`} />'],
    ['translated ternary', "export const view = <p>{ok ? t('yes') : t('no')}</p>"],
    ['empty alt', 'export const view = <img alt="" />'],
    ['empty template alt', 'export const view = <img alt={``} />'],
  ])('accepts JSX without literal text: %s', async (_, code) => {
    expect(await lintRuleIds(code)).not.toContain('no-restricted-syntax')
  })

  it('exempts test files from every threshold but not from the comment ban', async () => {
    const code = [
      ...statements(181),
      functionWithBodyLines(40),
      functionWithIfs(10),
      nestedIfs(4),
      'export const add = (a: number, b: number, c: number, d: number, e: number) => a',
      '// x',
    ].join('\n')
    const thresholdRules = [
      'max-lines',
      'max-lines-per-function',
      'complexity',
      'max-depth',
      'max-params',
    ]
    const productionRuleIds = await lintRuleIds(code)
    for (const rule of thresholdRules) {
      expect(productionRuleIds).toContain(rule)
    }
    const testRuleIds = await lintRuleIds(code, 'src/Fixture.test.tsx')
    expect(testRuleIds.filter((ruleId) => thresholdRules.includes(ruleId))).toEqual([])
    expect(testRuleIds).toContain('clean-code/no-comments')
  })

  it('exempts debt files from thresholds but still reports other files', async () => {
    const settings = { ...defaultSettings, debt: ['src/Legacy.tsx'] }
    const code = statements(181).join('\n')
    expect(await lintRuleIds(code, 'src/Legacy.tsx', settings)).not.toContain('max-lines')
    expect(await lintRuleIds(code, 'src/Other.tsx', settings)).toContain('max-lines')
  })

  it('exempts allowlisted files from the comment ban but still reports other files', async () => {
    const settings = { ...defaultSettings, commentAllowlist: ['src/Crypto.tsx'] }
    const code = '// secret\nexport const value = 1'
    expect(await lintRuleIds(code, 'src/Crypto.tsx', settings)).not.toContain(
      'clean-code/no-comments',
    )
    expect(await lintRuleIds(code, 'src/Other.tsx', settings)).toContain('clean-code/no-comments')
  })
})
