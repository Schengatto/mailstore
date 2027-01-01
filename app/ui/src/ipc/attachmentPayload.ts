import type { AttachmentHeader } from '../bindings'

export type Attachment = AttachmentHeader & { bytes: Uint8Array }

export class AttachmentPayloadError extends Error {
  constructor(reason: string) {
    super(`invalid attachment payload: ${reason}`)
    this.name = 'AttachmentPayloadError'
  }
}

const LENGTH_PREFIX_BYTES = 4

export function decodeAttachmentPayload(payload: ArrayBuffer): Attachment {
  const framed = new Uint8Array(payload)
  if (framed.byteLength < LENGTH_PREFIX_BYTES) {
    throw new AttachmentPayloadError('truncated length prefix')
  }
  const headerLength = new DataView(framed.buffer, framed.byteOffset).getUint32(0, true)
  const bytesStart = LENGTH_PREFIX_BYTES + headerLength
  if (bytesStart > framed.byteLength) {
    throw new AttachmentPayloadError('truncated header')
  }
  const header = parseHeader(framed.subarray(LENGTH_PREFIX_BYTES, bytesStart))
  return { ...header, bytes: framed.subarray(bytesStart) }
}

function parseHeader(encoded: Uint8Array): AttachmentHeader {
  const value = parseJson(new TextDecoder().decode(encoded))
  if (!isHeader(value)) {
    throw new AttachmentPayloadError('malformed header')
  }
  return { fileName: value.fileName, contentType: value.contentType }
}

function parseJson(text: string): unknown {
  try {
    return JSON.parse(text) as unknown
  } catch {
    return undefined
  }
}

function isHeader(value: unknown): value is AttachmentHeader {
  return (
    typeof value === 'object' &&
    value !== null &&
    'fileName' in value &&
    typeof value.fileName === 'string' &&
    'contentType' in value &&
    typeof value.contentType === 'string'
  )
}
