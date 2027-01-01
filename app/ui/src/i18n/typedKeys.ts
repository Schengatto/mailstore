import type { resources } from './options'

declare module 'i18next' {
  interface CustomTypeOptions {
    defaultNS: 'errors'
    resources: (typeof resources)['en']
  }
}
