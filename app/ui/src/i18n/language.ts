export type Language = 'en' | 'it'

export function detectLanguage(locale: string | undefined): Language {
  const primaryLanguage = locale?.split('-')[0]?.toLowerCase()
  return primaryLanguage === 'it' ? 'it' : 'en'
}
