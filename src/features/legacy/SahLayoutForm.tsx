// The layout a server owner states for their key in Keys: the mode, where the data, the IV or nonce, the tag and the
// size field are, chunks, and how the key file's bytes become the AES key. The studio checks it when it is saved.
import { useState, type ReactNode } from "react";
import type { SahKdf, SahLayout, SahMode, SahPos, SahStep } from "../../lib/api";
import { Button } from "../../components/ui/primitives";
import { defaultLayout, normalized } from "./sahLayout";

const FIELD = "h-7 min-w-0 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none";

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="flex flex-wrap items-center gap-2 py-0.5">
      <span className="w-36 shrink-0 text-xs text-text-2">{label}</span>
      {children}
    </div>
  );
}

function Num({ label, value, onChange, min = 0 }: { label: string; value: number; onChange: (n: number) => void; min?: number }) {
  return (
    <input
      aria-label={label}
      type="number"
      min={min}
      className={`${FIELD} w-24`}
      value={value}
      onChange={(e) => onChange(Math.max(min, Math.floor(Number(e.target.value) || 0)))}
    />
  );
}

function Check({ label, checked, onChange }: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="flex items-center gap-1 text-xs text-text-1">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}

/** An offset, from the file's start or before its end. */
function Place({ label, pos, onChange }: { label: string; pos: SahPos; onChange: (p: SahPos) => void }) {
  return (
    <>
      <Num label={`${label} offset`} value={pos.at} onChange={(at) => onChange({ ...pos, at })} />
      <Check label="before the end" checked={!!pos.fromEnd} onChange={(fromEnd) => onChange({ ...pos, fromEnd })} />
    </>
  );
}

const MODES: [SahMode, string][] = [
  ["gcm", "GCM"],
  ["cbc", "CBC"],
  ["ecb", "ECB"],
  ["ctr", "CTR"],
  ["cfb", "CFB (128-bit)"],
  ["ofb", "OFB"],
];
const STEPS: [SahStep, string][] = [
  ["xorBe", "chunk number xor its last 8 bytes"],
  ["addBe", "chunk number added to it"],
  ["xorLe", "chunk number xor its first 8 bytes (little-endian)"],
  ["stored", "each chunk starts with its own"],
];

function kdfOf(kind: SahKdf["kind"], len: number): SahKdf {
  switch (kind) {
    case "raw":
      return { kind };
    case "sha256":
      return { kind, len };
    case "hkdf":
      return { kind, salt: null, info: "", len };
    case "pbkdf2":
      return { kind, salt: { pos: { at: 0 }, len: 16 }, iterations: 10000, len };
  }
}

/** The form; `onSave` gets the layout with only its mode's fields. */
export function SahLayoutForm({ initial, busy, onSave, onCancel }: { initial: SahLayout | null; busy: boolean; onSave: (l: SahLayout) => void; onCancel: () => void }) {
  const [l, setL] = useState<SahLayout>(initial ?? defaultLayout());
  const set = (patch: Partial<SahLayout>) => setL((old) => ({ ...old, ...patch }));
  const gcm = l.mode === "gcm";
  const stored = l.chunk?.nonce === "stored";
  const kdf = l.kdf;
  const keyLen = kdf.kind === "raw" ? 32 : kdf.len;
  return (
    <div className="mt-1 rounded-sm border border-line bg-bg-1 p-2">
      <p className="pb-1 text-2xs text-text-3">
        The file is a header, the encrypted data, then a trailer. Offsets count from the file&rsquo;s start, or back from its end. The header and trailer
        are kept as they are when the client is saved, but for a new nonce or IV, the tag and the size.
      </p>
      <Row label="Mode">
        <select aria-label="Mode" className={FIELD} value={l.mode} onChange={(e) => set({ mode: e.target.value as SahMode })}>
          {MODES.map(([m, name]) => (
            <option key={m} value={m}>
              {name}
            </option>
          ))}
        </select>
      </Row>
      <Row label="Header, trailer (bytes)">
        <Num label="Header bytes" value={l.header} onChange={(header) => set({ header })} />
        <Num label="Trailer bytes" value={l.trailer} onChange={(trailer) => set({ trailer })} />
      </Row>
      {l.mode !== "ecb" && !stored && (
        <Row label={gcm ? "Nonce (12 bytes)" : "IV (16 bytes)"}>
          <select
            aria-label="Where the IV is"
            className={FIELD}
            value={l.iv.kind}
            onChange={(e) => {
              const kind = e.target.value as SahLayout["iv"]["kind"];
              set({ iv: kind === "at" ? { kind, pos: { at: 0 } } : { kind } });
            }}
          >
            <option value="at">in the file</option>
            <option value="fromKey">after the key in the key file</option>
            <option value="zero">zero</option>
          </select>
          {l.iv.kind === "at" && <Place label="IV" pos={l.iv.pos} onChange={(pos) => set({ iv: { kind: "at", pos } })} />}
        </Row>
      )}
      {gcm && (
        <>
          <Row label="Chunks">
            <Check label="in chunks, each with its tag after it" checked={!!l.chunk} onChange={(on) => set({ chunk: on ? { size: 65536, nonce: "xorBe" } : null })} />
            {l.chunk && (
              <>
                <Num label="Chunk bytes" min={16} value={l.chunk.size} onChange={(size) => set({ chunk: { ...l.chunk!, size } })} />
                <select aria-label="Each chunk's nonce" className={FIELD} value={l.chunk.nonce} onChange={(e) => set({ chunk: { ...l.chunk!, nonce: e.target.value as SahStep } })}>
                  {STEPS.map(([s, name]) => (
                    <option key={s} value={s}>
                      {name}
                    </option>
                  ))}
                </select>
              </>
            )}
          </Row>
          {!l.chunk && (
            <Row label="Tag (16 bytes)">
              <Place label="Tag" pos={l.tag ?? { at: 16, fromEnd: true }} onChange={(tag) => set({ tag })} />
            </Row>
          )}
          <Row label="Authenticated data">
            <Check label="the header" checked={l.aadHeader} onChange={(aadHeader) => set({ aadHeader })} />
          </Row>
        </>
      )}
      {(l.mode === "ecb" || l.mode === "cbc") && (
        <Row label="Padding">
          <Check label="PKCS#7" checked={l.padded} onChange={(padded) => set({ padded })} />
        </Row>
      )}
      <Row label="AES key">
        <select aria-label="Key derivation" className={FIELD} value={kdf.kind} onChange={(e) => set({ kdf: kdfOf(e.target.value as SahKdf["kind"], keyLen) })}>
          <option value="raw">the key file&rsquo;s bytes as they are</option>
          <option value="sha256">SHA-256 of them</option>
          <option value="hkdf">HKDF-SHA256 of them</option>
          <option value="pbkdf2">PBKDF2-HMAC-SHA256 of them</option>
        </select>
        {kdf.kind !== "raw" && (
          <select aria-label="Key size" className={FIELD} value={kdf.len} onChange={(e) => set({ kdf: { ...kdf, len: Number(e.target.value) } })}>
            <option value={16}>AES-128</option>
            <option value={24}>AES-192</option>
            <option value={32}>AES-256</option>
          </select>
        )}
      </Row>
      {(kdf.kind === "hkdf" || kdf.kind === "pbkdf2") && (
        <>
          <Row label="Salt">
            <Check label="in the file" checked={!!kdf.salt} onChange={(on) => set({ kdf: { ...kdf, salt: on ? { pos: { at: 0 }, len: 16 } : null } })} />
            {kdf.salt && (
              <>
                <Place label="Salt" pos={kdf.salt.pos} onChange={(pos) => set({ kdf: { ...kdf, salt: { ...kdf.salt!, pos } } })} />
                <Num label="Salt bytes" min={1} value={kdf.salt.len} onChange={(len) => set({ kdf: { ...kdf, salt: { ...kdf.salt!, len } } })} />
              </>
            )}
          </Row>
          {kdf.kind === "hkdf" && (
            <Row label="HKDF info">
              <input aria-label="HKDF info" className={`${FIELD} flex-1`} value={kdf.info} onChange={(e) => set({ kdf: { ...kdf, info: e.target.value } })} />
            </Row>
          )}
          {kdf.kind === "pbkdf2" && (
            <Row label="PBKDF2 rounds">
              <Num label="PBKDF2 rounds" min={1} value={kdf.iterations} onChange={(iterations) => set({ kdf: { ...kdf, iterations } })} />
            </Row>
          )}
        </>
      )}
      <Row label="Size field">
        <Check label="the plain index's size, little-endian" checked={!!l.size} onChange={(on) => set({ size: on ? { pos: { at: 8 }, width: 8 } : null })} />
        {l.size && (
          <>
            <Place label="Size" pos={l.size.pos} onChange={(pos) => set({ size: { ...l.size!, pos } })} />
            <select aria-label="Size width" className={FIELD} value={l.size.width} onChange={(e) => set({ size: { ...l.size!, width: Number(e.target.value) } })}>
              <option value={4}>4 bytes</option>
              <option value={8}>8 bytes</option>
            </select>
          </>
        )}
      </Row>
      <div className="flex gap-2 pt-2">
        <Button disabled={busy} onClick={() => onSave(normalized(l))}>
          Save layout
        </Button>
        <Button tone="ghost" disabled={busy} onClick={onCancel}>
          Cancel
        </Button>
      </div>
    </div>
  );
}
