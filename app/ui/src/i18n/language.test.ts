import { describe, expect, it } from 'vitest'
import { detectLanguage } from './language'

describe('detectLanguage', () => {
  it.each([
    ['it', 'it'],
    ['it-IT', 'it'],
    ['it-CH', 'it'],
    ['IT-it', 'it'],
    ['en', 'en'],
    ['en-US', 'en'],
    ['de-CH', 'en'],
    ['fr-IT', 'en'],
    ['ita', 'en'],
    ['', 'en'],
    [undefined, 'en'],
  ])('maps the locale %s to %s', (locale, language) => {
    expect(detectLanguage(locale)).toBe(language)
  })
})
