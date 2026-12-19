// Answers of the backend kept per scope and key while the scope's version stays the same (an archive's index, a project),
// so a tab shown again or a folder clicked again costs no call. Pure: Node tests it.

interface Scope<T> { version: string; answers: Map<string, Promise<T>> }

export interface KeyedCache<T> {
  /** The kept answer of `key`, else `load`'s. A new `version` of the scope forgets its old answers; a failed answer is
   *  forgotten, so the next ask tries again. */
  get(scope: string, version: string, key: string, load: () => Promise<T>): Promise<T>;
  /** An answer known without asking (a write answers with the new state). */
  set(scope: string, version: string, key: string, value: T): void;
}

export function keyedCache<T>(): KeyedCache<T> {
  const scopes = new Map<string, Scope<T>>();
  const answersOf = (scope: string, version: string) => {
    let s = scopes.get(scope);
    if (!s || s.version !== version) scopes.set(scope, (s = { version, answers: new Map() }));
    return s.answers;
  };
  return {
    get(scope, version, key, load) {
      const answers = answersOf(scope, version);
      let p = answers.get(key);
      if (!p) {
        const made = load();
        answers.set(key, (p = made));
        made.catch(() => answers.get(key) === made && answers.delete(key));
      }
      return p;
    },
    set(scope, version, key, value) {
      answersOf(scope, version).set(key, Promise.resolve(value));
    },
  };
}
