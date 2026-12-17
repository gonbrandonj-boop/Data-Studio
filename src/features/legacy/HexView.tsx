// The hex view of an old client's file: every file, in data.saf or beside data.sah, as rows of
// sixteen bytes with their offset and their printable ASCII. Pages of 64 KiB are read as the rows come into view; a
// change to the client's change list reads them again.

import { useCallback, useEffect, useRef, useState } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Binary } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { useChanges } from "../../lib/legacy/editApi";
import { textApi, type TextAt } from "../../lib/legacy/textApi";
import { EmptyState } from "../../components/ui/primitives";
import { bytesOf, hexRow, offsetDigits, PAGE_BYTES, ROW_BYTES } from "./text";

const ROW_HEIGHT = 23;
const COLUMN_LABELS = hexRow(0, Uint8Array.from({ length: ROW_BYTES }, (_, i) => i), 8).hex;

export default function HexView({ archiveId, at }: { archiveId: number; at: TextAt }) {
  const [size, setSize] = useState<number | null>(null);
  const [pages, setPages] = useState<Record<number, Uint8Array>>({});
  const [error, setError] = useState<string | null>(null);
  const asked = useRef(new Set<number>());
  const generation = useRef(0); // a page read before the last change list is dropped
  // The change list, read again when it changes: a file staged anew shows its new bytes.
  const changes = useChanges((s) => s[archiveId]);
  const atKey = JSON.stringify(at);

  const load = useCallback(
    (page: number) => {
      if (asked.current.has(page)) return;
      asked.current.add(page);
      const g = generation.current;
      textApi
        .hexPage(archiveId, at, page * PAGE_BYTES)
        .then((p) => {
          if (g !== generation.current) return;
          setSize(p.size);
          setPages((all) => ({ ...all, [page]: bytesOf(p.hex) }));
        })
        .catch((e) => {
          if (g !== generation.current) return;
          asked.current.delete(page);
          setError(errorMessage(e));
        });
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [archiveId, atKey],
  );

  useEffect(() => {
    generation.current += 1;
    asked.current = new Set();
    setPages({});
    setError(null);
    load(0);
  }, [load, changes]);

  const scrollRef = useRef<HTMLDivElement>(null);
  const rows = size === null ? 0 : Math.ceil(size / ROW_BYTES);
  const virtualizer = useVirtualizer({ count: rows, getScrollElement: () => scrollRef.current, estimateSize: () => ROW_HEIGHT, overscan: 30 });
  const items = virtualizer.getVirtualItems();
  const rowsPerPage = PAGE_BYTES / ROW_BYTES;

  useEffect(() => {
    const first = items[0]?.index;
    const last = items[items.length - 1]?.index;
    if (first === undefined || last === undefined) return;
    for (let p = Math.floor(first / rowsPerPage); p <= Math.floor(last / rowsPerPage); p++) load(p);
  }, [items, load, rowsPerPage]);

  if (error) return <EmptyState icon={Binary} title="The bytes could not be read">{error}</EmptyState>;
  if (size === 0) return <EmptyState icon={Binary} title="The file is empty" />;
  const digits = offsetDigits(size ?? 0);

  return (
    <div className="flex h-full min-h-0 flex-col bg-bg-0 font-mono text-xs tabular">
      <div ref={scrollRef} role="region" tabIndex={0} className="min-h-0 flex-1 overflow-auto focus-visible:outline-offset-[-2px]" aria-label="Bytes in hex" data-selectable>
        <div className="min-w-max">
          <div aria-hidden="true" className="studio-toolstrip sticky top-0 z-10 flex gap-6 border-b border-line px-4 py-2 text-text-2">
            <span style={{ width: `${digits}ch` }}>Offset</span>
            <span className="w-[48ch] whitespace-pre text-gold">{COLUMN_LABELS}</span>
            <span className="w-[16ch]">ASCII</span>
          </div>
          <div className="relative min-w-[82ch]" style={{ height: virtualizer.getTotalSize() }}>
            {items.map((item) => {
              const offset = item.index * ROW_BYTES;
              const page = pages[Math.floor(item.index / rowsPerPage)];
              const from = (item.index % rowsPerPage) * ROW_BYTES;
              const row = page ? hexRow(offset, page.subarray(from, from + ROW_BYTES), digits) : null;
              return (
                <div key={item.key} className="absolute left-0 flex w-full gap-6 px-4 whitespace-pre hover:bg-bg-3" style={{ top: item.start, height: ROW_HEIGHT, lineHeight: `${ROW_HEIGHT}px` }}>
                  <span className="text-text-3">{row?.offset ?? offset.toString(16).toUpperCase().padStart(digits, "0")}</span>
                  <span className="w-[48ch] shrink-0 text-text-0">{row?.hex ?? ""}</span>
                  <span className="text-text-2">{row?.text ?? ""}</span>
                </div>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
