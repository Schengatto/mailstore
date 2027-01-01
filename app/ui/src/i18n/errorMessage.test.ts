import { beforeAll, describe, expect, expectTypeOf, it } from 'vitest'
import i18n from '.'
import type { InputField, IpcError } from '../bindings'
import englishErrors from '../locales/en/errors.json'
import italianErrors from '../locales/it/errors.json'
import { errorMessage } from './errorMessage'

const codes = Object.keys(englishErrors.codes)
const fields = Object.keys(englishErrors.fields)

describe('error message tables', () => {
  it('hold exactly the IPC codes and input fields', () => {
    expectTypeOf<keyof typeof englishErrors.codes>().toEqualTypeOf<
      Exclude<IpcError['code'], 'InvalidInput'>
    >()
    expectTypeOf<keyof typeof englishErrors.fields>().toEqualTypeOf<InputField>()
  })

  it('have the same shape in Italian and in English', () => {
    expectTypeOf(italianErrors).toEqualTypeOf<typeof englishErrors>()
  })
})

describe.each([
  ['en', englishErrors],
  ['it', italianErrors],
])('errorMessage in %s', (language, texts) => {
  beforeAll(async () => {
    await i18n.changeLanguage(language)
  })

  it.each(codes)('translates the code %s', (code) => {
    const message = errorMessage({ code })

    expect(message).toBe(texts.codes[code as keyof typeof texts.codes])
    expect(message).not.toContain(code)
    expect(message).not.toBe(texts.unexpected)
  })

  it.each(fields)('translates the invalid field %s', (field) => {
    const message = errorMessage({ code: 'InvalidInput', field })

    expect(message).toBe(texts.fields[field as keyof typeof texts.fields])
    expect(message).not.toContain('fields.')
    expect(message).not.toBe(texts.unexpected)
  })

  it.each([
    ['a plain string', 'command not found'],
    ['null', null],
    ['undefined', undefined],
    ['a number', 7],
    ['an Error', new Error('secret detail')],
    ['an object without code', { field: 'Email' }],
    ['a non-string code', { code: 5 }],
    ['an unknown code', { code: 'SomethingElse' }],
    ['an inherited code', { code: 'toString' }],
    ['the constructor code', { code: 'constructor' }],
    ['InvalidInput without field', { code: 'InvalidInput' }],
    ['an unknown field', { code: 'InvalidInput', field: 'Nickname' }],
    ['an inherited field', { code: 'InvalidInput', field: 'toString' }],
    ['a non-string field', { code: 'InvalidInput', field: ['Email'] }],
  ])('gives the generic message for %s', (_description, rejection) => {
    expect(errorMessage(rejection)).toBe(texts.unexpected)
  })
})
