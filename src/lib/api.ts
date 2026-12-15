// Typed wrappers over the Tauri commands. The UI only ever sends opaque IDs;
// paths are resolved and checked in Rust.
import { invoke } from "@tauri-apps/api/core";

export type CategoryKey =
  | "image" | "video" | "audio" | "document" | "spreadsheet"
  | "presentation" | "archive" | "installer" | "code" | "other";

export interface Candidate { id: number; label: string; path: string; icon: string; default_selected: boolean }
export interface Root { display: string; label: string }
export type Phase = "enumerating" | "grouping" | "verifying" | "done";
export interface Progress { phase: Phase; files: number; done: number; total: number }

export interface FileEntry {
  id: number; display: string; name: string; size: number; modified: number;
  root: number; in_downloads: boolean; category: CategoryKey; links: number; removed: boolean;
}

export interface Status {
  scanning: boolean; has_results: boolean; stale: boolean; watching: boolean;
  progress: Progress | null; roots: Root[]; selected: number[];
}

export interface Bucket { key: string; label: string; bytes: number; copies: number }
export interface Summary {
  analyzed_bytes: number; files: number; redundant_copies: number; recoverable_bytes: number;
  groups: number; similar_groups: number; skipped: number; unverifiable: number;
  by_folder: Bucket[]; by_type: Bucket[]; by_age: Bucket[];
}
export interface Recommendation { title: string; detail: string }
export interface Overview { summary: Summary; roots: Root[]; downloads_root: number | null; recommendations: Recommendation[] }

export type KeepReason = "outside_downloads" | "oldest";
export interface Redundant {
  file: FileEntry; group: number; keep: FileEntry; reason: KeepReason; copies: number; locations: string[];
}
export type FileStatus = "keep" | "duplicate" | "similar" | "unique";
export interface FileRow extends FileEntry { status: FileStatus; group: number | null }
export interface Page<T> { items: T[]; total: number; page: number; page_size: number }
export interface GroupView {
  id: number; size: number; hash: string; wasted: number; keep: number; reason: KeepReason; members: FileEntry[];
}
export type ContextChoice = "versions" | "independent" | "later";
export interface SimilarView { key: string; members: FileEntry[]; context: ContextChoice | null }
export interface MovePreview { file: number; from: string; to_display: string; reason: string; conflict: string | null }
export interface OrganizeView { recommendations: Recommendation[]; moves: MovePreview[] }

export type Action =
  | { kind: "cache"; keep: number; keep_display: string; hash: string }
  | { kind: "move"; to_display: string };
export interface PlanOp { file: number; display: string; size: number; action: Action }
export interface Plan { id: string; created_at: number; ops: PlanOp[]; total_bytes: number }
export type Outcome =
  | { status: "cached"; detail: string }
  | { status: "trashed" }
  | { status: "moved"; detail: string }
  | { status: "blocked"; detail: string }
  | { status: "failed"; detail: string };
export interface OpResult { file: number; display: string; size: number; outcome: Outcome }

export interface CacheRow { id: string; original: string; name: string; size: number; deleted_at: number; expires_at: number }
export interface CacheView { entries: CacheRow[]; total_bytes: number; max_bytes: number; max_days: number }
export interface HistoryItem { file: string; size: number; status: string; detail: string }
export interface HistoryRecord { id: string; at: number; kind: string; done: boolean; items: HistoryItem[] }
export interface Settings { cache_max_gb: number; cache_max_days: number }
export interface Change { at: number; kind: string; path: string }

export const api = {
  candidates: () => invoke<Candidate[]>("get_candidates"),
  pickFolder: () => invoke<Candidate | null>("pick_folder"),
  startScan: (ids: number[]) => invoke<void>("start_scan", { ids }),
  cancelScan: () => invoke<void>("cancel_scan"),
  status: () => invoke<Status>("get_status"),
  overview: () => invoke<Overview>("get_overview"),
  redundant: (dim: string | null, key: string | null) => invoke<Redundant[]>("list_redundant", { dim, key }),
  files: (query: string, category: string | null, page: number) =>
    invoke<Page<FileRow>>("list_files", { query, category, page }),
  groups: (root: number | null, page: number, focus: number | null) =>
    invoke<Page<GroupView>>("list_groups", { root, page, focus }),
  similar: () => invoke<SimilarView[]>("list_similar"),
  saveContext: (key: string, choice: ContextChoice) => invoke<void>("save_context", { key, choice }),
  organize: () => invoke<OrganizeView>("get_organize"),
  cleanupPlan: (files: number[]) => invoke<Plan>("create_cleanup_plan", { files }),
  organizePlan: (files: number[]) => invoke<Plan>("create_organize_plan", { files }),
  execute: (planId: string) => invoke<OpResult[]>("execute_plan", { planId }),
  cache: () => invoke<CacheView>("list_cache"),
  restore: (id: string) => invoke<string>("restore_cached", { id }),
  history: () => invoke<HistoryRecord[]>("list_history"),
  settings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  setWatch: (enabled: boolean) => invoke<void>("set_watch", { enabled }),
  changes: () => invoke<Change[]>("get_changes"),
  reveal: (file: number) => invoke<void>("reveal", { file }),
};

/** Tauri rejects with the Rust error string; anything else is unexpected. */
export const errorText = (e: unknown): string => (typeof e === "string" ? e : "Error inesperado. Inténtalo de nuevo.");
