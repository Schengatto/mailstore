import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import { commands } from '../bindings'

describe('commands.vaultStatus', () => {
  afterEach(clearMocks)

  it('returns the locked state from vault_status', async () => {
    mockIPC((command) => (command === 'vault_status' ? { locked: true } : undefined))

    await expect(commands.vaultStatus()).resolves.toEqual({
      status: 'ok',
      data: { locked: true },
    })
  })

  it('returns the error code when the vault is locked', async () => {
    mockIPC(() => {
      throw { code: 'VaultLocked' }
    })

    await expect(commands.vaultStatus()).resolves.toEqual({
      status: 'error',
      error: { code: 'VaultLocked' },
    })
  })

  it('sends no arguments', async () => {
    const receivedArguments: unknown[] = []
    mockIPC((_command, args) => {
      receivedArguments.push(args)
      return { locked: false }
    })

    await commands.vaultStatus()

    expect(receivedArguments).toEqual([{}])
  })
})
