import type { Settings } from "../api";

/** The last part of a folder path, for labels. */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]+/).filter((p) => p !== "");
  return parts[parts.length - 1] ?? path;
}

/** What the header says is open: the folder reviewed in place, if any. */
export function sessionLabel(settings: Pick<Settings, "open_folder">): string {
  return settings.open_folder ? folderName(settings.open_folder) : "No folder";
}

/** Whether Print, Reject and Completed are all chosen, so photos can be
 * printed and rejected. */
export function outputsSet(
  settings: Pick<
    Settings,
    "print_folder" | "reject_folder" | "completed_folder"
  >,
): boolean {
  return !!(
    settings.print_folder &&
    settings.reject_folder &&
    settings.completed_folder
  );
}
