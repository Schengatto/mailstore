import i18n from '.'
import type { InputField, IpcError } from '../bindings'
import englishErrors from '../locales/en/errors.json'

type PlainCode = Exclude<IpcError['code'], 'InvalidInput'>

const codeMessages = englishErrors.codes satisfies Record<PlainCode, string>
const fieldMessages = englishErrors.fields satisfies Record<InputField, string>

type ErrorKey =
  'unexpected' | `codes.${keyof typeof codeMessages}` | `fields.${keyof typeof fieldMessages}`

export function errorMessage(rejection: unknown): string {
  return i18n.t(errorKey(rejection))
}

function errorKey(rejection: unknown): ErrorKey {
  if (!isRecord(rejection)) {
    return 'unexpected'
  }
  const { code, field } = rejection
  if (code === 'InvalidInput') {
    return isOwnKey(fieldMessages, field) ? `fields.${field}` : 'unexpected'
  }
  return isOwnKey(codeMessages, code) ? `codes.${code}` : 'unexpected'
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function isOwnKey<Table extends object>(table: Table, key: unknown): key is keyof Table & string {
  return typeof key === 'string' && Object.hasOwn(table, key)
}
