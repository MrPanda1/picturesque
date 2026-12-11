/** Joins a folder-relative `/`-separated path onto a folder. */
export function joinPath(folder: string, relative: string): string {
  const sep = folder.includes("\\") && !folder.includes("/") ? "\\" : "/";
  const base = folder.endsWith(sep) ? folder.slice(0, -1) : folder;
  return `${base}${sep}${relative.split("/").join(sep)}`;
}
