import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { afterEach, describe, expect, it } from 'vitest'
import { commands } from '../bindings'
import { AttachmentPayloadError, decodeAttachmentPayload } from './attachmentPayload'

function framed(header: object, bytes: number[]): ArrayBuffer {
  const encoded = new TextEncoder().encode(JSON.stringify(header))
  const payload = new Uint8Array(4 + encoded.length + bytes.length)
  new DataView(payload.buffer).setUint32(0, encoded.length, true)
  payload.set(encoded, 4)
  payload.set(bytes, 4 + encoded.length)
  return payload.buffer
}

function rawFrame(headerLength: number, header: string): ArrayBuffer {
  const encoded = new TextEncoder().encode(header)
  const payload = new Uint8Array(4 + encoded.length)
  new DataView(payload.buffer).setUint32(0, headerLength, true)
  payload.set(encoded, 4)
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

  it.each([
    ['an empty payload', new ArrayBuffer(0)],
    ['a truncated length prefix', new ArrayBuffer(3)],
    ['a header longer than the payload', rawFrame(100, '{}')],
    ['a header that is not JSON', rawFrame(3, '{{{')],
    ['a header that is not an object', rawFrame(4, 'null')],
    ['a header without a content type', framed({ fileName: 'a' }, [])],
    ['a file name that is not a string', framed({ fileName: 1, contentType: 'a/b' }, [])],
    ['a content type that is not a string', framed({ fileName: 'a', contentType: [] }, [])],
  ])('rejects %s', (_, payload) => {
    expect(() => decodeAttachmentPayload(payload)).toThrow(AttachmentPayloadError)
  })
})
