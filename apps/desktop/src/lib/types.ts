export interface Project { id: string; name: string; path: string; mode: 'git' | 'snapshot' | 'hybrid'; archived: boolean; exclusions?: string[] }
export interface Drive { volume_id: string; mount_root: string; device_id: number; filesystem: string; read_only: boolean; external: boolean }
export interface Vault { id: string; schema: number; path: string; drive: Drive }
export interface Version { id: string; project_id: string; vault_id: string; git_commit_id: string; git_ref: string; state: string; created_at_ms: number; mode?: Project['mode']; kopia_snapshot_id?: string | null; kopia_root_id?: string | null; source_stamp?: { metadata_digest: string; content_digest: string | null; bytes: number } | null; message?: string }
export interface Job { id: string; version: Version; state: string; error_code: string | null }
export interface Change { kind: string; path: string; previous_path: string | null; size: number | null }
export type SignatureState = 'valid' | 'unsigned' | 'other_installation' | 'invalid';
export interface Commit { id: string; author: string; created_at_ms: number; message: string }
export interface Scan { head: string; branch: string | null; changes: Change[] }
export interface LeftOut { total: number; bytes: number; paths: string[] }
export interface ApiError { code: string; message?: string }
export type Language = 'fr' | 'en';
export type Theme = 'dark' | 'light';
export interface Preferences { language: Language | 'auto'; theme: Theme | 'auto'; compact: boolean }
export interface Snapshot {
  projects: Project[]; vaults: Vault[]; versions: Version[]; jobs: Job[];
  volumes: { drive: Drive; free_bytes: number | null; total_bytes: number | null }[];
  scans: Record<string, { scan: Scan; scanned_at_ms: number; total_changes?: number }>;
  preferences: Preferences; system_language?: Language | null; version: string; drive_error: ApiError | null; signatures?: Record<string, SignatureState>; fixture?: boolean;
}
export interface Detail { project: Project; versions: Version[]; scan: Scan | null; pending: Change[]; files: string[]; working_total?: number; pending_total?: number; files_total?: number; comparison_error?: ApiError; error?: ApiError; readme?: string | null; commits?: Commit[] }
export type Action = { kind: 'sync'; projects: string[]; vault_id: string; message?: string } | { kind: 'initialize'; mount: string; name: string } | { kind: 'archive'; project_id: string } | { kind: 'restore'; version_id: string; target: string } | { kind: 'register'; name: string; path: string; mode: Project['mode']; exclusions: string[] } | { kind: 'setup_snapshots'; vault_id: string } | { kind: 'policy'; project_id: string; exclusions: string[] } | { kind: 'resume'; job_id: string } | { kind: 'verify'; version_id: string } | { kind: 'create_repo'; name: string; path: string; message: string } | { kind: 'commit'; project_id: string; message: string; vault_id: string | null } | { kind: 'sign'; vault_id: string };
export interface Plan { id: string; expires_at_ms: number; preview: {kind: Action['kind']; projects?: { id: string; name: string; head: string; path: string; mode?: Project['mode']; exclusions?: string[]; left_out?: LeftOut | null }[]; vault?: Vault; drive?: Drive; project?: Project; version?: Version; target?: string; mode?: Project['mode']; exclusions?: string[]; name?: string; catalogue_format_upgrade?: number; job_id?: string; message?: string; changes?: Change[]; files_total?: number; ignored?: string[]; left_out?: LeftOut; links?: string[]; sensitive?: string[]} }
export type Request = {op: 'snapshot'} | {op: 'add_project'; name: string; path: string} | {op: 'rename'; project_id: string; name: string} | {op: 'scan'; project_ids: string[]} | {op: 'details'; project_id: string} | {op: 'diff'; project_id: string; path: string} | {op: 'preferences'; preferences: Preferences} | {op: 'plan'; action: Action} | {op: 'apply'; plan_id: string} | {op: 'apply_secret'; plan_id: string; password: string; recovery_ack: boolean} | {op: 'storage_stats'; vault_id: string} | {op: 'discard'; plan_id: string} | {op: 'cancel'} | {op: 'disks'} | {op: 'pick_folder'; title: string} | {op: 'file'; project_id: string; path: string} | {op: 'commit_diff'; project_id: string; commit: string};
export type Route = 'overview' | 'projects' | 'detail' | 'history' | 'storage' | 'mcp' | 'settings';
