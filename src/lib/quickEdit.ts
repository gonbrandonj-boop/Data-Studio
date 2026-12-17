/** Whether an archive entry is the table `file`, whatever its case, separators or the folder above it. */
export const isFile = (entry: string, file: string): boolean => `\\${entry.replaceAll("/", "\\").toLowerCase()}`.endsWith(`\\${file}`);
