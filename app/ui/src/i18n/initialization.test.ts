import { createInstance } from 'i18next'
import { afterEach, describe, expect, it, vi } from 'vitest'
import englishErrors from '../locales/en/errors.json'
import { i18nOptions } from './options'

async function loadWithLocale(locale: string) {
  vi.resetModules()
  vi.spyOn(navigator, 'language', 'get').mockReturnValue(locale)
  const { default: i18n } = await import('.')
  return i18n
}

describe('i18n initialization', () => {
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it.each([
    ['it-CH', 'it'],
    ['de-DE', 'en'],
  ])('uses the navigator locale %s as language %s', async (locale, language) => {
    const i18n = await loadWithLocale(locale)

    expect(i18n.language).toBe(language)
    expect(document.documentElement.lang).toBe(language)
  })

  it('is ready to translate as soon as it is imported', async () => {
    const i18n = await loadWithLocale('en')

    expect(i18n.t('unexpected')).toBe(englishErrors.unexpected)
  })

  it('falls back to English for a key missing in Italian', () => {
    const instance = createInstance()
    void instance.init({
      ...i18nOptions('it'),
      resources: { en: { errors: { unexpected: 'English text' } }, it: { errors: {} } },
    })

    expect(instance.t('unexpected')).toBe('English text')
  })

  it('leaves values unescaped because React escapes the output', () => {
    expect(i18nOptions('en').interpolation?.escapeValue).toBe(false)
  })
})
