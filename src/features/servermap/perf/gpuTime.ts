// How long the graphics card took for a picture, where the browser measures it (WebGL 2 with
// EXT_disjoint_timer_query_webgl2). One picture is timed at a time: its answer comes some pictures later, and the next
// one is timed once it has. Where it is not measured, or the answer was spoilt (the card says so: "disjoint"), nothing
// is said: no number is made up.

/** What is used of a WebGL 2 context. */
export interface TimerGl {
  getExtension(name: string): unknown;
  createQuery?: () => unknown;
  deleteQuery?: (query: never) => void;
  beginQuery?: (target: number, query: never) => void;
  endQuery?: (target: number) => void;
  getQueryParameter?: (query: never, name: number) => unknown;
  getParameter(name: number): unknown;
  QUERY_RESULT?: number;
  QUERY_RESULT_AVAILABLE?: number;
}

export interface GpuTime {
  /** Whether the card's time can be measured here. */
  measured: boolean;
  /** The latest picture timed, in milliseconds; null before the first answer, and where it is not measured. */
  ms: number | null;
  /** Before a picture is drawn: takes the answer that waits, and times this picture when none does. */
  begin(): void;
  /** After it is drawn. */
  end(): void;
  /** Frees the query that waits. */
  dispose(): void;
}

/** Pictures an answer is waited for before it is given up (a lost context never answers). */
const WAIT_MOST = 600;

export function gpuTime(gl: TimerGl | null): GpuTime {
  const ext = gl?.getExtension("EXT_disjoint_timer_query_webgl2") as { TIME_ELAPSED_EXT: number; GPU_DISJOINT_EXT: number } | null | undefined;
  const can = !!(gl && ext && gl.createQuery && gl.beginQuery && gl.endQuery && gl.getQueryParameter && gl.deleteQuery && gl.QUERY_RESULT !== undefined && gl.QUERY_RESULT_AVAILABLE !== undefined);
  let open: unknown = null, waiting: unknown = null, waited = 0;
  const out: GpuTime = {
    measured: can,
    ms: null,
    begin() {
      if (!can || !gl || !ext || open) return;
      if (waiting) {
        const ready = gl.getQueryParameter!(waiting as never, gl.QUERY_RESULT_AVAILABLE!) === true;
        if (!ready && ++waited < WAIT_MOST) return;
        // Asked whenever an answer is taken: the card clears its mark of a spoilt time when it is read.
        const spoilt = gl.getParameter(ext.GPU_DISJOINT_EXT) === true, ns = ready ? Number(gl.getQueryParameter!(waiting as never, gl.QUERY_RESULT!)) : NaN;
        // A spoilt time, and an answer given up, say nothing: the time before them is not this picture's.
        out.ms = ready && !spoilt && Number.isFinite(ns) ? ns / 1e6 : null;
        gl.deleteQuery!(waiting as never);
        waiting = null;
      }
      const query = gl.createQuery!();
      if (!query) return;
      gl.beginQuery!(ext.TIME_ELAPSED_EXT, query as never);
      [open, waited] = [query, 0];
    },
    end() {
      if (!open || !gl || !ext) return;
      gl.endQuery!(ext.TIME_ELAPSED_EXT);
      [waiting, open] = [open, null];
    },
    dispose() {
      if (open && gl && ext) gl.endQuery!(ext.TIME_ELAPSED_EXT);
      for (const q of [open, waiting]) if (q && gl) gl.deleteQuery!(q as never);
      open = waiting = null;
    },
  };
  return out;
}
