import i18n from '.'
import englishGuide from '../locales/en/guide.md?raw'
import italianGuide from '../locales/it/guide.md?raw'
import { detectLanguage, type Language } from './language'

const guides: Record<Language, string> = { en: englishGuide, it: italianGuide }

export function activeGuide(): string {
  return guides[detectLanguage(i18n.language)]
}
