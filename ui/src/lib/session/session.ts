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

type Outputs = Pick<
  Settings,
  "print_folder" | "reject_folder" | "completed_folder" | "staging_folder"
>;

/** What the Review screen says while folders are missing; `null` when
 * photos can be printed and rejected. Printing needs Print, Completed and
 * Staging; rejecting needs Reject. */
export function outputsNotice(settings: Outputs): string | null {
  const missing = (
    [
      ["Print", settings.print_folder],
      ["Reject", settings.reject_folder],
      ["Completed", settings.completed_folder],
      ["Staging", settings.staging_folder],
    ] as const
  )
    .filter(([, path]) => !path)
    .map(([name]) => name);
  if (missing.length === 0) return null;
  const names =
    missing.length === 1
      ? `the ${missing[0]} folder`
      : `the ${missing.slice(0, -1).join(", ")} and ${missing.at(-1)} folders`;
  const blocked = [
    missing.some((m) => m !== "Reject") && "printing",
    missing.includes("Reject") && "rejecting",
  ]
    .filter(Boolean)
    .join(" or ");
  return `Set ${names} in Settings before ${blocked}.`;
}

const NEEDS = {
  print: ["Print", "Completed", "Staging"],
  reject: ["Reject"],
  // A reprint only reads Completed.
  reprint: ["Print", "Staging"],
} as const;

/** Why the Print, Reject or Reprint button cannot be used yet; `null` when the
 * folders it needs are set. */
export function actionBlocked(
  settings: Outputs,
  action: keyof typeof NEEDS,
): string | null {
  const paths: Record<string, string | null> = {
    Print: settings.print_folder,
    Reject: settings.reject_folder,
    Completed: settings.completed_folder,
    Staging: settings.staging_folder,
  };
  const missing = NEEDS[action].filter((name) => !paths[name]);
  if (missing.length === 0) return null;
  const names =
    missing.length === 1
      ? `the ${missing[0]} folder`
      : `the ${missing.slice(0, -1).join(", ")} and ${missing.at(-1)} folders`;
  return `Set ${names} in Settings first.`;
}
