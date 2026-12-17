/** Whether a word of `name` starts with `query`. */
export const byWord = (name: string, query: string): boolean => ` ${name}`.toLowerCase().includes(` ${query.trim().toLowerCase()}`);
