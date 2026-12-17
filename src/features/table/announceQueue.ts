// One drain chain for a live region. Messages that arrive before a flush sets its text join that batch (". "). A set
// text stays at least HOLD ms; messages arriving meanwhile queue up and flush when the hold ends: clear, then the joined
// text SET_DELAY ms later, so a repeated message is still re-read. `defer` is injected so tests can drive time.
const HOLD = 500;
const SET_DELAY = 30;

export function createAnnouncer(emit: (text: string) => void, defer: (fn: () => void, ms: number) => void) {
  const queue: string[] = [];
  let busy = false;
  const flush = () => {
    busy = true;
    emit("");
    defer(() => {
      emit(queue.splice(0).join(". "));
      defer(() => {
        busy = false;
        if (queue.length) flush();
      }, HOLD);
    }, SET_DELAY);
  };
  return (message: string) => {
    queue.push(message);
    if (!busy) flush();
  };
}
