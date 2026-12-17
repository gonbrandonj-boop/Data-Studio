// Keeps a failure while rendering one screen from blanking the whole window: the screen shows the error instead, and
// switching tabs (a new key) renders it afresh. A change of `retry` does that for a failed screen only. `fallback` shows instead
// of the error, for a part that the screen can do without.

import { Component, type ErrorInfo, type ReactNode } from "react";
import { CircleAlert } from "lucide-react";

export class ErrorBoundary extends Component<{ children: ReactNode; retry?: number; fallback?: ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("screen failed to render", error, info.componentStack);
  }

  componentDidUpdate(before: { retry?: number }) {
    if (this.state.error && before.retry !== this.props.retry) this.setState({ error: null });
  }

  render() {
    const { error } = this.state;
    if (!error) return this.props.children;
    if (this.props.fallback !== undefined) return this.props.fallback;
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 px-8 text-center">
        <div className="flex h-11 w-11 items-center justify-center rounded-md border border-err/40 bg-bg-2 text-err">
          <CircleAlert size={20} strokeWidth={1.5} />
        </div>
        <div className="text-base font-semibold text-text-0">This screen failed to render</div>
        <div className="max-w-lg font-mono text-xs break-words text-text-2" data-selectable>
          {error.message}
        </div>
        <button
          type="button"
          className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2.5 text-sm text-text-0 hover:bg-bg-3"
          onClick={() => this.setState({ error: null })}
        >
          Try again
        </button>
      </div>
    );
  }
}
