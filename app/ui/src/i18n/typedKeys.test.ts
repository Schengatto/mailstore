import type { ParseKeys } from 'i18next'
import { describe, expectTypeOf, it } from 'vitest'
import i18n from '.'

type Translates<Key extends string> = typeof i18n.t extends (key: Key) => unknown ? true : false

describe('typed translation keys', () => {
  it('accepts a key of the English resources', () => {
    expectTypeOf<'codes.VaultLocked'>().toExtend<ParseKeys>()
    expectTypeOf<Translates<'codes.VaultLocked'>>().toEqualTypeOf<true>()
  })

  it('rejects a key that does not exist', () => {
    expectTypeOf<'codes.NoSuchCode'>().not.toExtend<ParseKeys>()
    expectTypeOf<Translates<'codes.NoSuchCode'>>().toEqualTypeOf<false>()
  })
})
