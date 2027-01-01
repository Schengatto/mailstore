import i18next from 'i18next'
import { initReactI18next } from 'react-i18next'
import { detectLanguage } from './language'
import { i18nOptions } from './options'

const language = detectLanguage(navigator.language)

void i18next.use(initReactI18next).init(i18nOptions(language))
document.documentElement.lang = language

export default i18next
