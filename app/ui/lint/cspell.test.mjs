import { resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { spellCheckDocument } from 'cspell-lib'
import { describe, expect, it } from 'vitest'

const repositoryRoot = resolve(fileURLToPath(new URL('../../..', import.meta.url)))
const configPath = resolve(repositoryRoot, 'cspell.json')

const spellCheckTimeoutMs = 60_000

const misspelledWord = ['r', 'e', 'c', 'i', 'e', 'v', 'e'].join('')
const italianWord = ['B', 'e', 'n', 'v', 'e', 'n', 'u', 't', 'o'].join('')

function checkDocument(relativePath, text, languageId) {
  const uri = pathToFileURL(resolve(repositoryRoot, relativePath)).href
  return spellCheckDocument(
    { uri, text, languageId },
    { noConfigSearch: true, configFile: configPath },
    {},
  )
}

describe('cspell repository configuration', () => {
  it(
    'flags a misspelled word in code',
    async () => {
      const result = await checkDocument(
        'app/ui/src/Fixture.ts',
        `const ${misspelledWord}Message = 1\n`,
        'typescript',
      )
      expect(result.issues.map((issue) => issue.text)).toContain(misspelledWord)
    },
    spellCheckTimeoutMs,
  )

  it(
    'accepts words from cspell-words.txt',
    async () => {
      const result = await checkDocument(
        'app/ui/src/Fixture.ts',
        'const tauriVault = 1\n',
        'typescript',
      )
      expect(result.issues).toEqual([])
    },
    spellCheckTimeoutMs,
  )

  it(
    'ignores locale files',
    async () => {
      const result = await checkDocument(
        'app/ui/src/locales/it.json',
        `{ "welcome": "${italianWord}" }\n`,
        'json',
      )
      expect(result.checked).toBe(false)
    },
    spellCheckTimeoutMs,
  )

  it(
    'flags the same text outside the locale folder',
    async () => {
      const result = await checkDocument(
        'app/ui/src/Fixture.json',
        `{ "welcome": "${italianWord}" }\n`,
        'json',
      )
      expect(result.issues.map((issue) => issue.text)).toContain(italianWord)
    },
    spellCheckTimeoutMs,
  )
})
