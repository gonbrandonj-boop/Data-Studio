// A server's encrypted data.sah layout as its owner states it in Keys: a starting point, the fields each mode keeps
// (the studio checks the rest when it is saved) and a one-line summary. Pure, for the form and its tests.
import type { SahKdf, SahLayout, SahMode, SahPos } from "../../lib/api.ts";

/** AES-256-GCM, a 12-byte nonce first and the tag last: what a new layout starts from. */
export function defaultLayout(): SahLayout {
  return {
    mode: "gcm",
    kdf: { kind: "raw" },
    header: 12,
    trailer: 16,
    iv: { kind: "at", pos: { at: 0 } },
    tag: { at: 16, fromEnd: true },
    aadHeader: false,
    padded: true,
    chunk: null,
    size: null,
  };
}

const isGcm = (m: SahMode) => m === "gcm";
const isBlock = (m: SahMode) => m === "ecb" || m === "cbc";

/** `layout` with only the fields its mode has: GCM's tag, header authentication and chunks; ECB and CBC's padding;
 * no IV for ECB or for chunks that store their own nonces. */
export function normalized(layout: SahLayout): SahLayout {
  const gcm = isGcm(layout.mode);
  const chunk = gcm ? layout.chunk : null;
  const stored = chunk?.nonce === "stored";
  return {
    ...layout,
    iv: layout.mode === "ecb" || stored ? { kind: "zero" } : layout.iv,
    tag: gcm && !chunk ? (layout.tag ?? { at: 16, fromEnd: true }) : null,
    aadHeader: gcm && layout.aadHeader,
    padded: isBlock(layout.mode) && layout.padded,
    chunk,
  };
}

const where = (p: SahPos) => (p.fromEnd ? `${p.at} bytes before the end` : `byte ${p.at}`);

function kdfWords(kdf: SahKdf): string | null {
  switch (kdf.kind) {
    case "raw":
      return null;
    case "sha256":
      return "key hashed with SHA-256";
    case "hkdf":
      return "key from HKDF-SHA256";
    case "pbkdf2":
      return `key from PBKDF2 (${kdf.iterations} rounds)`;
  }
}

/** One line for the list: `GCM, 12-byte header, nonce at byte 0, tag 16 bytes before the end`. */
export function layoutWords(layout: SahLayout): string {
  const l = normalized(layout);
  const parts = [l.mode.toUpperCase()];
  if (l.header) parts.push(`${l.header}-byte header`);
  const iv = isGcm(l.mode) ? "nonce" : "IV";
  if (l.chunk?.nonce === "stored") parts.push(`${l.chunk.size}-byte chunks, each with its nonce`);
  else if (l.mode !== "ecb")
    parts.push(l.iv.kind === "at" ? `${iv} at ${where(l.iv.pos)}` : l.iv.kind === "fromKey" ? `${iv} from the key file` : `zero ${iv}`);
  if (l.chunk && l.chunk.nonce !== "stored") parts.push(`${l.chunk.size}-byte chunks`);
  if (l.tag) parts.push(`tag at ${where(l.tag)}`);
  if (l.aadHeader) parts.push("header authenticated");
  if (isBlock(l.mode)) parts.push(l.padded ? "PKCS#7 padded" : "not padded");
  const kdf = kdfWords(l.kdf);
  if (kdf) parts.push(kdf);
  if (l.size) parts.push(`size at ${where(l.size.pos)}`);
  return parts.join(", ");
}
