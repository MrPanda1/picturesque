import type { AnalysisStatus } from "./generated/AnalysisStatus";
import type { AppEvent } from "./generated/AppEvent";
import type { AppInfo } from "./generated/AppInfo";
import type { ImportSource } from "./generated/ImportSource";
import type { JobsArgs } from "./generated/JobsArgs";
import type { JobView } from "./generated/JobView";
import type { LogArgs } from "./generated/LogArgs";
import type { LogEntry } from "./generated/LogEntry";
import type { PipelineStatus } from "./generated/PipelineStatus";
import type { PhotoDetail } from "./generated/PhotoDetail";
import type { LibraryStats } from "./generated/LibraryStats";
import type { PhotoFacets } from "./generated/PhotoFacets";
import type { PhotoPage } from "./generated/PhotoPage";
import type { PhotoQuery } from "./generated/PhotoQuery";
import type { OpenOperation } from "./generated/OpenOperation";
import type { PrintResult } from "./generated/PrintResult";
import type { PrintedPage } from "./generated/PrintedPage";
import type { PaperStatus } from "./generated/PaperStatus";
import type { PrintDay } from "./generated/PrintDay";
import type { RejectResult } from "./generated/RejectResult";
import type { ResolveAction } from "./generated/ResolveAction";
import type { ResolveResult } from "./generated/ResolveResult";
import type { SeriesEditView } from "./generated/SeriesEditView";
import type { SeriesView } from "./generated/SeriesView";
import type { Settings } from "./generated/Settings";
import type { SettingsUpdate } from "./generated/SettingsUpdate";
import type { UndoResult } from "./generated/UndoResult";
import { selectTransport, type ImageSize, type PairView } from "./transport";

export { ApiError } from "./error";
export type { GearStats } from "./generated/GearStats";
export type { LibraryStats } from "./generated/LibraryStats";
export type { AnalysisStatus } from "./generated/AnalysisStatus";
export type { AppEvent } from "./generated/AppEvent";
export type { AppInfo } from "./generated/AppInfo";
export type { ImportSource } from "./generated/ImportSource";
export type { JobFilter } from "./generated/JobFilter";
export type { JobStage } from "./generated/JobStage";
export type { JobView } from "./generated/JobView";
export type { LogEntry } from "./generated/LogEntry";
export type { LogLevel } from "./generated/LogLevel";
export type { PipelineStatus } from "./generated/PipelineStatus";
export type { ImportSettings } from "./generated/ImportSettings";
export type { PhotoDetail } from "./generated/PhotoDetail";
export type { PhotoFacets } from "./generated/PhotoFacets";
export type { PhotoPage } from "./generated/PhotoPage";
export type { PhotoQuery } from "./generated/PhotoQuery";
export type { PhotoSummary } from "./generated/PhotoSummary";
export type { PhotoSort } from "./generated/PhotoSort";
export type { CameraKey } from "./generated/CameraKey";
export type { SeriesEditView } from "./generated/SeriesEditView";
export type { SeriesView } from "./generated/SeriesView";
export type { Settings } from "./generated/Settings";
export type { RecentFolder } from "./generated/RecentFolder";
export type { SettingsUpdate } from "./generated/SettingsUpdate";
export type { RejectResult } from "./generated/RejectResult";
export type { UndoResult } from "./generated/UndoResult";
export type { PrintResult } from "./generated/PrintResult";
export type { PrintedPage } from "./generated/PrintedPage";
export type { PaperStatus } from "./generated/PaperStatus";
export type { PrintDay } from "./generated/PrintDay";
export type { PaperSettings } from "./generated/PaperSettings";
export type { PrintedPhoto } from "./generated/PrintedPhoto";
export type { OpenOperation } from "./generated/OpenOperation";
export type { ResolveAction } from "./generated/ResolveAction";
export type { ResolveResult } from "./generated/ResolveResult";
export {
  canPickFolders,
  canReveal,
  pickFolders,
  revealInFolder,
} from "./dialogs";
export type { ImageSize, PairView } from "./transport";

const transport = selectTransport();

/** Returns the backend application's name and version. */
export function appInfo(): Promise<AppInfo> {
  return transport.call<AppInfo>("app_info");
}

/** Returns the saved settings (defaults if none were saved). */
export function getSettings(): Promise<Settings> {
  return transport.call<Settings>("get_settings");
}

/**
 * Validates and saves a change to some settings and returns the result.
 * Rejects with an `invalid_arguments` ApiError whose message explains the problem.
 */
export function updateSettings(update: SettingsUpdate): Promise<Settings> {
  return transport.call<Settings>("update_settings", update);
}

/**
 * Reviews `path` in place instead of the folder open now (ADR-0013).
 * Returns the settings as the folder sees them.
 */
export function openFolder(path: string): Promise<Settings> {
  return transport.call<Settings>("open_folder", { path });
}

/** The open folder as an import source (none when no folder is open). */
export function listImportSources(): Promise<ImportSource[]> {
  return transport.call<ImportSource[]>("list_import_sources");
}

/** Turns automatic import of new photos in a folder on or off. */
export function setImportSourceWatch(
  id: number,
  watch: boolean,
): Promise<ImportSource> {
  return transport.call<ImportSource>("set_import_source_watch", {
    id,
    watch,
  });
}

/** Scans one folder (or all) for new photos now. */
export function scanImportSources(id?: number): Promise<PipelineStatus> {
  return transport.call<PipelineStatus>(
    "scan_import_sources",
    id === undefined ? {} : { id },
  );
}

/** Counts and current work of the import pipeline. */
export function pipelineStatus(): Promise<PipelineStatus> {
  return transport.call<PipelineStatus>("pipeline_status");
}

/** Photos in the import pipeline, newest first. */
export function pipelineJobs(args: JobsArgs = {}): Promise<JobView[]> {
  return transport.call<JobView[]>("pipeline_jobs", args);
}

/** The import pipeline log, newest first. */
export function pipelineLog(args: LogArgs = {}): Promise<LogEntry[]> {
  return transport.call<LogEntry[]>("pipeline_log", args);
}

/** Queues failed photos again (all, or those listed). */
export function retryFailedImports(ids?: number[]): Promise<PipelineStatus> {
  return transport.call<PipelineStatus>(
    "retry_failed_imports",
    ids === undefined ? {} : { ids },
  );
}

/** Subscribes to backend events; returns an unsubscribe function. */
export function onAppEvent(handler: (event: AppEvent) => void): () => void {
  return transport.subscribe(handler);
}

/** Everything known about a photo, formatted for display. */
export function getPhoto(photoId: number): Promise<PhotoDetail> {
  return transport.call<PhotoDetail>("get_photo", { photo_id: photoId });
}

/**
 * URL of a photo's cached image (`grid`: 512 px, `preview`: 2048 px, `full`:
 * native size). `view` picks the file of a RAW+JPEG pair; without it, the
 * `pair_view` setting does. `version` (`PhotoSummary.version`) makes the
 * URL change with the photo's contents.
 */
export function imageUrl(
  photoId: number,
  size: ImageSize,
  view?: PairView,
  version?: string,
): string {
  return transport.imageUrl(photoId, size, view, version);
}

/**
 * URL of the cached image of the JPEG print `operation` copied, from the
 * Completed folder (the Printed tab). `version` is `PrintedPhoto.version`.
 */
export function printedImageUrl(
  operation: number,
  size: ImageSize,
  version?: string,
): string {
  return transport.printedImageUrl(operation, size, version);
}

/** A page of photos matching the filters (default: newest first, 200 per page). */
export function queryPhotos(query: PhotoQuery = {}): Promise<PhotoPage> {
  return transport.call<PhotoPage>("query_photos", query);
}

/**
 * Values present in the library, for building filters. With a filter,
 * `total` and `days` count only matching photos; option lists stay complete.
 */
export function photoFacets(filter?: PhotoQuery): Promise<PhotoFacets> {
  return transport.call<PhotoFacets>(
    "photo_facets",
    filter ? { filter } : undefined,
  );
}

/** Photos per camera and lens, and focal lengths per camera. */
export function libraryStats(): Promise<LibraryStats> {
  return transport.call<LibraryStats>("library_stats");
}

/** How many photos background analysis has finished. */
export function analysisStatus(): Promise<AnalysisStatus> {
  return transport.call<AnalysisStatus>("analysis_status");
}

/** Analyzes these photos next (for example the ones on screen). */
export function prioritizeAnalysis(
  photoIds: number[],
): Promise<AnalysisStatus> {
  return transport.call<AnalysisStatus>("prioritize_analysis", {
    photo_ids: photoIds,
  });
}

/** The series a photo belongs to, with its ranking. */
export function photoSeries(photoId: number): Promise<SeriesView> {
  return transport.call<SeriesView>("photo_series", { photo_id: photoId });
}

/** Splits or joins series before a photo (`null` removes the correction). */
export function editSeries(
  photoId: number,
  edit: SeriesEditView | null,
): Promise<SeriesView> {
  return transport.call<SeriesView>("edit_series", {
    photo_id: photoId,
    edit,
  });
}

/** Makes a photo the best of its series, or withdraws that choice. */
export function chooseBest(
  photoId: number,
  best: boolean,
): Promise<SeriesView> {
  return transport.call<SeriesView>("choose_best", {
    photo_id: photoId,
    best,
  });
}

/**
 * Moves a photo's files into the Reject folder and removes it from Review.
 * Rejects with a `routing_failed` ApiError, saying why and where the photo
 * is, when it could not be moved; nothing changes then.
 */
export function rejectPhoto(photoId: number): Promise<RejectResult> {
  return transport.call<RejectResult>("reject_photo", { photo_id: photoId });
}

/**
 * Undoes the latest Print or Reject not undone yet; again steps further
 * back. `null` when there is nothing to undo.
 */
export function undoLast(): Promise<UndoResult | null> {
  return transport.call<UndoResult | null>("undo_last");
}

/**
 * Sends `copies` copies of a photo's JPEG to the Print folder, then moves
 * the photo to Completed. Rejects with `routing_failed` when nothing was
 * sent (the photo is still in Review), or `print_incomplete` when some
 * copies reached Print and the operator must finish or cancel the print
 * (`openOperations`, `resolveOperation`). With `rejectRest`, the other
 * photos of its series are rejected once it is printed, in one Undo with
 * it; `not_rejected` says why that stopped, if it did.
 */
export function printPhoto(
  photoId: number,
  copies: number,
  rejectRest = false,
): Promise<PrintResult> {
  return transport.call<PrintResult>("print_photo", {
    photo_id: photoId,
    copies,
    reject_rest: rejectRest,
  });
}

/**
 * Sends `copies` more copies of the JPEG a committed print (or reprint)
 * `operation` copied, from Completed, which keeps it. Errors as for
 * `printPhoto`; `routing_failed` too when the JPEG is gone from Completed
 * or changed there.
 */
export function reprintPhoto(
  operation: number,
  copies: number,
): Promise<PrintResult> {
  return transport.call<PrintResult>("reprint_photo", { operation, copies });
}

/** Prints and reprints since `since` (UTC, ISO 8601), newest first, and
 * when the newest earlier one still in Completed was made. */
export function printedPhotos(since: string): Promise<PrintedPage> {
  return transport.call<PrintedPage>("printed_photos", { since });
}

/** Prints left in the printer's paper pack (below zero when more were
 * sent than it holds), and prints per pack. */
export function paperStatus(): Promise<PaperStatus> {
  return transport.call<PaperStatus>("paper_status");
}

/** Sets the prints left now: a new pack, or the printer's own count. */
export function setPaperLeft(left: number): Promise<PaperStatus> {
  return transport.call<PaperStatus>("set_paper_left", { left });
}

/** Prints and reprints since `since` (UTC, ISO 8601) per local day,
 * newest day first; days without prints are left out. */
export function printHistory(since: string): Promise<PrintDay[]> {
  return transport.call<PrintDay[]>("print_history", {
    since,
    utc_offset_minutes: -new Date().getTimezoneOffset(),
  });
}

/** Operations that stopped halfway, oldest first. */
export function openOperations(): Promise<OpenOperation[]> {
  return transport.call<OpenOperation[]>("open_operations");
}

/** What startup recovery did with actions a crash interrupted, one line
 * each; empty once read. */
export function recoveryReport(): Promise<string[]> {
  return transport.call<string[]>("recovery_report");
}

/** Sends the remaining copies of an unfinished print, or cancels it; a
 * reject or undo fixed by hand is dismissed. */
export function resolveOperation(
  operation: number,
  action: ResolveAction,
): Promise<ResolveResult> {
  return transport.call<ResolveResult>("resolve_operation", {
    operation,
    action,
  });
}
