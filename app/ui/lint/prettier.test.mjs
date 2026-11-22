import { fileURLToPath } from 'node:url'
import * as prettier from 'prettier'
import { describe, expect, it } from 'vitest'

const fixturePath = fileURLToPath(new URL('../src/Fixture.ts', import.meta.url))

async function checkAgainstRepositoryStyle(code) {
  const repositoryOptions = await prettier.resolveConfig(fixturePath)
  return prettier.check(code, { ...repositoryOptions, filepath: 'Fixture.ts' })
}

describe('Prettier repository style', () => {
  it('rejects code that breaks the repository style', async () => {
    expect(await checkAgainstRepositoryStyle('const a = "x";\n')).toBe(false)
  })

  it('accepts code in the repository style', async () => {
    expect(await checkAgainstRepositoryStyle("const a = 'x'\n")).toBe(true)
  })
})
