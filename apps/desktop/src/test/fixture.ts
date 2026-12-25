import type { Snapshot } from '../lib/types';
export const fixture: Snapshot = {
  projects: [{ id: '00000000-0000-4000-8000-000000000001', name: 'Projet Atlas', path: '/synthetic/source', mode: 'git', archived: false }],
  vaults: [{ id: '00000000-0000-4000-8000-000000000002', schema: 1, path: '/synthetic/volume/vault', drive: { volume_id: 'synthetic', mount_root: '/synthetic/volume', device_id: 1, filesystem: 'ext4', external: true, read_only: false } }],
  versions: [], jobs: [], volumes: [{ drive: { volume_id: 'synthetic', mount_root: '/synthetic/volume', device_id: 1, filesystem: 'ext4', external: true, read_only: false }, total_bytes: 1024 ** 3, free_bytes: 512 * 1024 ** 2 }],
  scans: {}, preferences: { language: 'fr', theme: 'dark', compact: false }, drive_error: null, version: '0.2.0', fixture: true,
};
