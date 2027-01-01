import { describe, expect, it } from 'vitest'
import i18n from '.'
import englishGuide from '../locales/en/guide.md?raw'
import italianGuide from '../locales/it/guide.md?raw'
import { activeGuide } from './guide'

describe('activeGuide', () => {
  it('has a different non-empty guide for each language', () => {
    expect(englishGuide.trim()).not.toBe('')
    expect(italianGuide.trim()).not.toBe('')
    expect(italianGuide).not.toBe(englishGuide)
  })

  it.each([
    ['en', englishGuide],
    ['it', italianGuide],
    ['it-CH', italianGuide],
    ['fr', englishGuide],
  ])('returns the guide for the active language %s', async (language, guide) => {
    await i18n.changeLanguage(language)

    expect(activeGuide()).toBe(guide)
  })
})
