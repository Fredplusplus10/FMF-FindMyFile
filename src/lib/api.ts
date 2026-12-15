// Typed wrappers over the Tauri commands. The UI only ever sends opaque IDs;
// paths are resolved and checked in Rust.
import { invoke } from "@tauri-apps/api/core";

export type CategoryKey =
  | "image" | "video" | "audio" | "document" | "spreadsheet"
  | "presentation" | "archive" | "installer" | "code" | "other";

export interface Candidate { id: number; label: string; path: string; icon: string; default_selected: boolean }
export interface Root { display: string; label: string }
export type Phase = "enumerating" | "grouping" | "verifying" | "done";
/** `done` and `total` count files of the current `pass` (1 quick read, 2 full read, 3 byte by byte). */
export interface Progress { phase: Phase; files: number; pass: number; done: number; total: number }
export type ScanEnd = { status: "done" } | { status: "cancelled" } | { status: "failed"; detail: string };

export interface FileEntry {
  id: number; display: string; name: string; size: number; modified: number; root: number; in_downloads: boolean;
  category: CategoryKey; links: number; alias_of: number | null; unverified: boolean; removed: boolean;
}

export interface Status {
  busy: "scan" | "change" | null; has_results: boolean; stale: boolean;
  /** Folders being watched right now; empty when tracking is off. */
  watched: string[];
  tracker_warning: string | null; progress: Progress | null; roots: Root[]; selected: number[];
  /** Why this window may not change files; null when it may. */
  write_block: string | null;
  notices: string[];
}

export type Dim = "folder" | "type" | "age";
/** One block of the first level of the map. */
export interface BucketRef { dim: Dim; key: string; label: string }
export interface Bucket { key: string; label: string; bytes: number; copies: number }
export interface Summary {
  analyzed_bytes: number; files: number; redundant_copies: number; recoverable_bytes: number;
  groups: number; similar_groups: number; skipped: number; unverifiable: number;
  by_folder: Bucket[]; by_type: Bucket[]; by_age: Bucket[];
}
export interface Recommendation { title: string; detail: string }
export interface Overview { summary: Summary; roots: Root[]; recommendations: Recommendation[] }
export interface GroupTile { group: number; file: number; name: string; category: CategoryKey; copies: number; bytes: number }
export interface Exploration { tiles: GroupTile[]; rest_groups: number; rest_copies: number; rest_bytes: number }
export interface Skipped { display: string; reason: { kind: string; detail?: string } }

export type KeepReason = "outside_downloads" | "oldest" | "shortest_path" | "chosen";
export type FileStatus = "keep" | "duplicate" | "similar" | "linked" | "unverified" | "unique";
export interface FileRow extends FileEntry { status: FileStatus; group: number | null }
export interface Page<T> { items: T[]; total: number; page: number; page_size: number }
export interface GroupRow { id: number; size: number; wasted: number; files: number; keep: FileEntry; reason: KeepReason }
/** The kept copy is always the first member of the first page. */
export interface GroupView extends GroupRow { members: Page<FileEntry> }
export type ContextChoice = "versions" | "independent" | "later";
export interface SimilarView { key: string; members: FileEntry[]; context: ContextChoice | null }
export interface SimilarPage { total: number; index: number; hidden: number; group: SimilarView | null }
export interface MovePreview { file: number; category: CategoryKey; from: string; to_display: string; reason: string; conflict: string | null }
export interface OrganizeView { recommendations: Recommendation[]; moves: Page<MovePreview>; ready: number[] }

export type Action =
  | { kind: "cache"; keep: number; keep_display: string; hash: string }
  | { kind: "move"; to_display: string };
export interface PlanOp { file: number; display: string; size: number; action: Action }
export interface Plan { id: string; created_at: number; ops: PlanOp[]; total_bytes: number }
export interface Outcome { status: "cached" | "moved" | "blocked"; detail: string }
export interface OpResult { file: number; display: string; size: number; outcome: Outcome }
export interface Execution { results: OpResult[]; warning: string | null }

export interface CacheRow { id: string; original: string; name: string; size: number; deleted_at: number; old: boolean; restorable: boolean }
export interface CacheView {
  entries: Page<CacheRow>; total_bytes: number; max_bytes: number; max_days: number; orphans: { name: string; size: number }[];
}
export interface Restored { path: string; warning: string | null }
export interface HistoryItem { file: string; size: number; status: string; detail: string }
export interface HistoryRecord { id: string; at: number; kind: string; done: boolean; items: HistoryItem[] }
export interface HistoryLog { records: HistoryRecord[]; total: number; unreadable: number }
export interface Settings { cache_max_gb: number; cache_max_days: number; identity: string }
export interface Change { at: number; kind: string; path: string }
export type Place = { kind: "file"; id: number } | { kind: "cached"; id: string } | { kind: "cache" };

/** Rows per page in every list the engine sends. */
export const PAGE_SIZE = 50;

export const api = {
  candidates: () => invoke<Candidate[]>("get_candidates"),
  pickFolder: () => invoke<Candidate | null>("pick_folder"),
  startScan: (ids: number[]) => invoke<void>("start_scan", { ids }),
  /** Stops the analysis, or the operations of a plan that have not started. */
  cancel: () => invoke<void>("cancel"),
  status: () => invoke<Status>("get_status"),
  overview: () => invoke<Overview>("get_overview"),
  explore: (dim: Dim, key: string) => invoke<Exploration>("explore_bucket", { dim, key }),
  skipped: (page: number) => invoke<Page<Skipped>>("list_skipped", { page }),
  files: (query: string, category: string | null, root: number | null, page: number) =>
    invoke<Page<FileRow>>("list_files", { query, category, root, page }),
  groups: (bucket: BucketRef | null, page: number, focus: number | null) =>
    invoke<Page<GroupRow>>("list_groups", { bucket: bucket && [bucket.dim, bucket.key], page, focus }),
  group: (id: number, page: number) => invoke<GroupView>("get_group", { id, page }),
  suggested: (group: number) => invoke<number[]>("suggested_copies", { group }),
  chooseKeeper: (group: number, file: number) => invoke<void>("choose_keeper", { group, file }),
  similar: (index: number, file: number | null, hidden: boolean) => invoke<SimilarPage>("get_similar", { index, file, hidden }),
  saveContext: (key: string, choice: ContextChoice) => invoke<void>("save_context", { key, choice }),
  organize: (page: number) => invoke<OrganizeView>("get_organize", { page }),
  cleanupPlan: (files: number[]) => invoke<Plan>("create_cleanup_plan", { files }),
  organizePlan: (files: number[]) => invoke<Plan>("create_organize_plan", { files }),
  execute: (planId: string) => invoke<Execution>("execute_plan", { planId }),
  cache: (page: number) => invoke<CacheView>("list_cache", { page }),
  restore: (id: string) => invoke<Restored>("restore_cached", { id }),
  history: (page: number) => invoke<HistoryLog>("list_history", { page }),
  settings: () => invoke<Settings>("get_settings"),
  saveLimits: (maxGb: number, maxDays: number) => invoke<Settings>("save_limits", { maxGb, maxDays }),
  setIdentity: (id: string) => invoke<void>("set_identity", { id }),
  setWatch: (enabled: boolean) => invoke<void>("set_watch", { enabled }),
  changes: () => invoke<Change[]>("get_changes"),
  reveal: (place: Place) => invoke<void>("reveal", { place }),
};

/** Tauri rejects with the Rust error string; anything else is unexpected. */
export const errorText = (e: unknown): string => (typeof e === "string" ? e : "Error inesperado. Inténtalo de nuevo.");
