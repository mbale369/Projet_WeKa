import { describe, expect, it } from 'vitest';
import { projectState } from '../components/panels';
import { fixture } from '../test/fixture';
describe('project status evidence', () => {
  it('requires a scan and an exact verified commit match', () => {
    const data = structuredClone(fixture), project = data.projects[0];
    expect(projectState(project, data)).toBe('unscanned');
    data.scans[project.id] = { scan: { head: 'a'.repeat(40), branch: 'main', changes: [] }, scanned_at_ms: 1700000000000 };
    expect(projectState(project, data)).toBe('unbacked');
    data.versions = [{ id: 'v', project_id: project.id, vault_id: data.vaults[0].id, git_commit_id: 'a'.repeat(40), git_ref: 'ref', state: 'verified', created_at_ms: 1700000000000 }];
    expect(projectState(project, data)).toBe('verified');
    expect(projectState(project, data, 'another-vault')).toBe('unbacked');
    data.scans[project.id].scan.changes = [{ kind: 'modified', path: 'data.txt', previous_path: null, size: 10 }];
    expect(projectState(project, data)).toBe('dirty');
    data.scans[project.id].scan.changes = [];
    data.scans[project.id].total_changes = 1200;
    expect(projectState(project, data)).toBe('dirty');
  });
});
