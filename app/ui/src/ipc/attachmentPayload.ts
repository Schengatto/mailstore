import type { AttachmentHeader } from '../bindings'

export type Attachment = AttachmentHeader & { bytes: Uint8Array }

const LENGTH_PREFIX_BYTES = 4

export function decodeAttachmentPayload(payload: ArrayBuffer): Attachment {
  const framed = new Uint8Array(payload)
  const headerLength = new DataView(framed.buffer).getUint32(framed.byteOffset, true)
  const bytesStart = LENGTH_PREFIX_BYTES + headerLength
  const header = JSON.parse(
    new TextDecoder().decode(framed.subarray(LENGTH_PREFIX_BYTES, bytesStart)),
  ) as AttachmentHeader
  return { ...header, bytes: framed.subarray(bytesStart) }
}
