import type { InitOptions } from 'i18next'
import englishErrors from '../locales/en/errors.json'
import italianErrors from '../locales/it/errors.json'
import type { Language } from './language'

export const resources = {
  en: { errors: englishErrors },
  it: { errors: italianErrors },
} as const

export function i18nOptions(language: Language): InitOptions {
  return {
    resources,
    lng: language,
    fallbackLng: 'en',
    ns: ['errors'],
    defaultNS: 'errors',
    interpolation: { escapeValue: false },
    initAsync: false,
  }
}
