import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import { commands } from '../bindings'
import { decodeAttachmentPayload } from './attachmentPayload'

function framed(header: object, bytes: number[]): ArrayBuffer {
  const encoded = new TextEncoder().encode(JSON.stringify(header))
  const payload = new Uint8Array(4 + encoded.length + bytes.length)
  new DataView(payload.buffer).setUint32(0, encoded.length, true)
  payload.set(encoded, 4)
  payload.set(bytes, 4 + encoded.length)
  return payload.buffer
}

describe('decodeAttachmentPayload', () => {
  afterEach(clearMocks)

  it('splits the response of messages_get_attachment into header and bytes', async () => {
    const header = { fileName: 'naïve.pdf', contentType: 'application/pdf' }
    mockIPC((command) =>
      command === 'messages_get_attachment' ? framed(header, [0, 255]) : undefined,
    )

    const result = await commands.messagesGetAttachment(1, 0)

    expect(result.status).toBe('ok')
    if (result.status !== 'ok') return
    const attachment = decodeAttachmentPayload(result.data)
    expect(attachment.fileName).toBe('naïve.pdf')
    expect(attachment.contentType).toBe('application/pdf')
    expect(Array.from(attachment.bytes)).toEqual([0, 255])
  })

  it('also accepts the number array of the postMessage fallback', () => {
    const header = { fileName: 'a.bin', contentType: 'application/octet-stream' }
    const numbers = Array.from(new Uint8Array(framed(header, [7])))

    const attachment = decodeAttachmentPayload(numbers as unknown as ArrayBuffer)

    expect(Array.from(attachment.bytes)).toEqual([7])
  })
})
