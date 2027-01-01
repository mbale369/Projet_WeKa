import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import App from './App';
import { call } from './lib/api';
import type { Request } from './lib/types';
import { useDesktop } from './store';
import { fixture } from './test/fixture';
import fr from './i18n/fr.json';
import en from './i18n/en.json';
import { DetailPanel, Diff } from './components/panels';
vi.mock('./lib/api', async (original) => ({ ...await original<typeof import('./lib/api')>(), call: vi.fn() }));
let data = structuredClone(fixture);
beforeEach(() => {
  vi.spyOn(window, 'scrollTo').mockImplementation(() => undefined);
  vi.spyOn(navigator, 'language', 'get').mockReturnValue('fr-FR');
  data = structuredClone(fixture);
  useDesktop.setState({ snapshot: null, route: 'overview', selected: '', query: '', vaultId: '', detail: null, busy: null, error: null, notice: '' });
  vi.mocked(call).mockReset();
  vi.mocked(call).mockImplementation(async <T,>(request: Request): Promise<T> => {
    if (request.op === 'snapshot') return structuredClone(data) as T;
    if (request.op === 'preferences') { data.preferences = request.preferences; return request.preferences as T; }
    if (request.op === 'plan') return { id: '00000000-0000-4000-8000-000000000003', expires_at_ms: Date.now() + 120000, preview: { kind: 'sync', projects: [{ id: data.projects[0].id, name: data.projects[0].name, path: data.projects[0].path, head: 'a'.repeat(40) }], vault: data.vaults[0] } } as T;
    return {} as T;
  });
});
afterEach(() => { cleanup(); vi.restoreAllMocks(); });
describe('Desktop UI boundary', () => {
  it('shows a replugged vault volume as mounted, but not another volume', async () => {
    data.volumes[0].drive.device_id = 33;
    const view = render(<App />);
    expect(await screen.findByRole('heading', { name: fr.driveReady })).toBeTruthy();
    view.unmount(); data.volumes[0].drive.volume_id = 'other-volume'; render(<App />);
    expect(await screen.findByRole('heading', { name: fr.driveUnavailable })).toBeTruthy();
  });
  it('detects a plugged and an unplugged disk without any click', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const volumes = data.volumes; data.volumes = [];
      const base = vi.mocked(call).getMockImplementation()!;
      vi.mocked(call).mockImplementation(async <T,>(request: Request) => request.op === 'disks' ? structuredClone({ volumes: data.volumes, drive_error: null }) as T : base(request) as Promise<T>);
      render(<App />); await screen.findByRole('heading', { name: fr.driveUnavailable });
      await vi.advanceTimersByTimeAsync(3100);
      expect(vi.mocked(call).mock.calls.filter(([r]) => r.op === 'snapshot')).toHaveLength(1);
      data.volumes = volumes; await vi.advanceTimersByTimeAsync(3100);
      expect(await screen.findByRole('heading', { name: fr.driveReady })).toBeTruthy();
      expect(screen.getByText(fr.diskSeen)).toBeTruthy();
      data.volumes = []; await vi.advanceTimersByTimeAsync(3100);
      expect(await screen.findByText(fr.diskGone)).toBeTruthy();
    } finally { vi.useRealTimers(); }
  });
  it('offers any writable disk, whatever its format, and shows the signature', async () => {
    const drive = data.volumes[0].drive;
    data.signatures = { [data.vaults[0].id]: 'valid' };
    data.volumes.push({ ...data.volumes[0], drive: { ...drive, volume_id: 'card', mount_root: '/run/media/me/CARTE', filesystem: 'exfat' } }, { ...data.volumes[0], drive: { ...drive, volume_id: 'locked', mount_root: '/media/VERROU', filesystem: 'ntfs', read_only: true } }, { ...data.volumes[0], drive: { ...drive, volume_id: 'fixed', mount_root: '/mnt/fixe' } });
    render(<App />); await screen.findByText(fr.easy.signature.valid);
    expect(screen.getByRole('heading', { name: `${fr.easy.newDisk} : CARTE` })).toBeTruthy();
    expect(screen.getByText(fr.easy.diskFormat.replace('{format}', 'exFAT'))).toBeTruthy();
    expect(screen.getByText(fr.easy.diskReadOnly)).toBeTruthy();
    expect(screen.queryByRole('heading', { name: `${fr.easy.newDisk} : fixe` })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: fr.easy.useDisk }));
    await waitFor(() => expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'plan' && r.action.kind === 'initialize' && r.action.mount === '/run/media/me/CARTE')).toBe(true));
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'apply')).toBe(false);
  });
  it('saves a version in one form and requires consent for sensitive files', async () => {
    const project = data.projects[0];
    data.scans[project.id] = { scan: { head: 'a'.repeat(40), branch: 'main', changes: [{ kind: 'added', path: '.env', previous_path: null, size: 1 }] }, scanned_at_ms: 1 };
    const base = vi.mocked(call).getMockImplementation()!;
    vi.mocked(call).mockImplementation(async <T,>(request: Request) => request.op === 'plan' ? { id: 'p', expires_at_ms: Date.now() + 1000, preview: { kind: 'commit', message: 'Menu', files_total: 1, changes: data.scans[project.id].scan.changes, sensitive: ['.env'], target: project.path } } as T : base(request) as Promise<T>);
    render(<App />); await screen.findByText(project.name);
    fireEvent.click(screen.getByRole('button', { name: fr.easy.save }));
    fireEvent.change(screen.getByLabelText(fr.easy.saveMessage), { target: { value: 'Menu' } });
    fireEvent.click(screen.getByRole('button', { name: fr.review }));
    const confirm = await screen.findByRole<HTMLButtonElement>('button', { name: fr.ui.confirm.commit });
    expect(vi.mocked(call).mock.calls.find(([r]) => r.op === 'plan')?.[0]).toEqual({ op: 'plan', action: { kind: 'commit', project_id: project.id, message: 'Menu', vault_id: data.vaults[0].id } });
    expect(confirm.disabled).toBe(true);
    fireEvent.click(screen.getByLabelText(fr.easy.sensitiveAck));
    expect(confirm.disabled).toBe(false);
  });
  it('turns an ordinary folder into a project after a preview', async () => {
    const base = vi.mocked(call).getMockImplementation()!;
    vi.mocked(call).mockImplementation(async <T,>(request: Request) => {
      if (request.op === 'pick_folder') return { path: '/home/test/Mon projet' } as T;
      if (request.op === 'add_project') throw { code: 'not_a_repository' };
      return base(request) as Promise<T>;
    });
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.add }));
    fireEvent.click(screen.getByRole('button', { name: fr.easy.browse }));
    await waitFor(() => expect(screen.getByLabelText<HTMLInputElement>(fr.name).value).toBe('Mon projet'));
    fireEvent.click(screen.getByRole('button', { name: fr.submit }));
    await waitFor(() => expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'plan' && r.action.kind === 'create_repo' && r.action.path === '/home/test/Mon projet')).toBe(true));
  });
  it('warns about files .gitignore leaves out and offers to leave shortcuts out', async () => {
    const base = vi.mocked(call).getMockImplementation()!;
    vi.mocked(call).mockImplementation(async <T,>(request: Request) => {
      if (request.op !== 'plan' || request.action.kind !== 'register') return base(request) as Promise<T>;
      const { name, path, mode, exclusions } = request.action, links = exclusions.includes('media/assets') ? [] : ['media/assets'];
      return { id: 'p', expires_at_ms: Date.now() + 1000, preview: { kind: 'register', name, target: path, mode, exclusions, links, left_out: { total: 2, bytes: 5300, paths: ['exports', 'film.mov'] } } } as T;
    });
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.add }));
    fireEvent.change(screen.getByLabelText(fr.path), { target: { value: '/home/test/Videos' } });
    fireEvent.change(screen.getByLabelText(fr.name), { target: { value: 'Videos' } });
    fireEvent.change(screen.getByLabelText(fr.mode), { target: { value: 'snapshot' } });
    fireEvent.click(screen.getByRole('button', { name: fr.review }));
    expect(await screen.findByText(/^2 élément/)).toBeTruthy();
    expect(screen.getByText('exports, film.mov')).toBeTruthy();
    const confirm = () => screen.getByRole<HTMLButtonElement>('button', { name: fr.ui.confirm.register });
    expect(confirm().disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: fr.easy.linksExclude }));
    await waitFor(() => expect(confirm().disabled).toBe(false));
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'plan' && r.action.kind === 'register' && r.action.name === 'Videos' && r.action.exclusions.join() === '.git,media/assets')).toBe(true);
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'apply')).toBe(false);
  });
  it('provides a labelled keyboard shortcut to the main content in both languages', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    const skip = screen.getByRole('link', { name: 'Aller au contenu principal' });
    expect(skip.getAttribute('href')).toBe('#main');
    fireEvent.click(skip);
    expect(document.activeElement).toBe(screen.getByRole('main'));
    fireEvent.click(screen.getByRole('button', { name: fr.nav.settings }));
    fireEvent.change(screen.getByLabelText(fr.language), { target: { value: 'en' } });
    expect(await screen.findByRole('link', { name: 'Skip to main content' })).toBeTruthy();
  });
  it.each(['snapshot', 'git', 'hybrid'] as const)('offers file text comparisons only for Git-backed modes: %s', (mode) => {
    const onDiff = vi.fn();
    render(<DetailPanel detail={{ project: { ...data.projects[0], mode }, versions: [], scan: null, pending: [], files: ['model.bin'] }}
      data={data} tab="files" setTab={vi.fn()} diff={null} t={fr} busy={false}
      onDiff={onDiff} onRestore={vi.fn()} onRename={vi.fn()} onArchive={vi.fn()} />);
    expect(screen.getByText('model.bin')).toBeTruthy();
    const fileButton = screen.queryByRole('button', { name: 'model.bin' });
    if (mode === 'snapshot') {
      expect(fileButton).toBeNull();
      expect(screen.getByText(fr.smart.preview)).toBeTruthy();
      expect(screen.queryByText(fr.selectFile)).toBeNull();
      expect(onDiff).not.toHaveBeenCalled();
    } else {
      expect(fileButton).not.toBeNull();
      fireEvent.click(fileButton!);
      expect(onDiff).toHaveBeenCalledWith('model.bin');
    }
  });
  it('renders real model fields without fabricating verified status before scan', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    expect(screen.getByText(fr.unscanned)).toBeTruthy();
    expect(screen.getByText(fr.fixture)).toBeTruthy();
    expect(screen.queryByText(fr.verified)).toBeNull();
  });
  it('keeps the project creation fields labelled and sends only explicit input', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.add }));
    fireEvent.change(screen.getByLabelText(fr.name), { target: { value: 'New synthetic project' } });
    fireEvent.change(screen.getByLabelText(fr.path), { target: { value: '/synthetic/new' } });
    fireEvent.click(screen.getByRole('button', { name: fr.submit }));
    await waitFor(() => expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'add_project' && r.path === '/synthetic/new' && r.name === 'New synthetic project')).toBe(true));
  });
  it('does not execute a plan when only its preview was requested', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.syncAll }));
    await screen.findByRole('dialog');
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'apply')).toBe(false);
    fireEvent.click(screen.getByRole('button', { name: fr.cancel }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'apply')).toBe(false);
  });
  it('persists preferences through the backend before changing language', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.nav.settings }));
    fireEvent.change(screen.getByLabelText(fr.language), { target: { value: 'en' } });
    await screen.findByText(en.preferences);
    expect(document.documentElement.lang).toBe('en');
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'preferences' && r.preferences.language === 'en')).toBe(true);
  });
  it('follows the computer language and mode, live, until the person chooses', async () => {
    let dark = false; const listeners = new Set<() => void>();
    vi.stubGlobal('matchMedia', () => ({ get matches() { return dark; }, addEventListener: (_: string, f: () => void) => listeners.add(f), removeEventListener: (_: string, f: () => void) => listeners.delete(f) }));
    try {
      data.preferences = { language: 'auto', theme: 'auto', compact: false }; data.system_language = 'en';
      render(<App />); await screen.findByText('Projet Atlas');
      expect([document.documentElement.lang, document.documentElement.dataset.theme]).toEqual(['en', 'light']);
      dark = true; act(() => listeners.forEach((notify) => notify()));
      expect(document.documentElement.dataset.theme).toBe('dark');
      fireEvent.click(screen.getByRole('button', { name: en.nav.settings }));
      expect(screen.getByRole<HTMLSelectElement>('combobox', { name: en.language }).value).toBe('auto');
      expect(screen.getByText(`${en.ui.sameAsPc} (${en.dark})`)).toBeTruthy();
      fireEvent.change(screen.getByLabelText(en.theme), { target: { value: 'light' } });
      await waitFor(() => expect(document.documentElement.dataset.theme).toBe('light'));
      fireEvent.change(screen.getByLabelText(en.language), { target: { value: 'fr' } });
      await screen.findByText(fr.preferences);
      expect(data.preferences).toEqual({ language: 'fr', theme: 'light', compact: false });
    } finally { cleanup(); vi.unstubAllGlobals(); }
  });
  it('answers in one sentence whether projects are safe and never offers a backup without the disk', async () => {
    const view = render(<App />); expect(await screen.findByRole('heading', { name: fr.ui.status.checkOne })).toBeTruthy();
    view.unmount(); data.volumes = []; render(<App />);
    expect(await screen.findByRole('heading', { name: fr.ui.status.unplugged })).toBeTruthy();
    expect(screen.getByRole<HTMLButtonElement>('button', { name: fr.syncAll }).disabled).toBe(true);
    expect(screen.getByRole<HTMLButtonElement>('button', { name: fr.sync }).disabled).toBe(true);
  });
  it('marks added and removed lines without hiding their signs', () => {
    const view = render(<Diff text={'diff --git a/x b/x\n@@ -1 +1 @@\n-avant\n+après'} />);
    expect(view.container.querySelector('[data-line=removed]')?.textContent).toBe('-avant');
    expect(view.container.querySelector('[data-line=added]')?.textContent).toBe('+après');
  });
  it('describes MCP permissions without pretending to configure an agent', async () => {
    render(<App />); await screen.findByText('Projet Atlas');
    fireEvent.click(screen.getByRole('button', { name: fr.nav.settings }));
    fireEvent.click(screen.getByRole('button', { name: fr.nav.mcp }));
    await screen.findByRole('heading', { name: fr.agent.title });
    expect(screen.getByText(fr.agent.status)).toBeTruthy();
    expect(screen.getByText(fr.agent.privacy)).toBeTruthy();
    expect(vi.mocked(call).mock.calls.every(([r]) => r.op === 'snapshot')).toBe(true);
  });
  it('requests a resume plan without applying a partial snapshot job', async () => {
    const jobId = '00000000-0000-4000-8000-000000000004';
    data.jobs.push({ id: jobId, state: 'partial', error_code: 'interrupted', version: {
      id: '00000000-0000-4000-8000-000000000005', project_id: data.projects[0].id,
      vault_id: data.vaults[0].id, git_commit_id: '', git_ref: '',
      state: 'partial', created_at_ms: 1, mode: 'snapshot',
    } });
    render(<App />);
    fireEvent.click(await screen.findByRole('button', { name: fr.smart.resume }));
    await waitFor(() => expect(vi.mocked(call).mock.calls.some(([r]) =>
      r.op === 'plan' && r.action.kind === 'resume' && r.action.job_id === jobId,
    )).toBe(true));
    expect(vi.mocked(call).mock.calls.some(([r]) => r.op === 'apply' || r.op === 'apply_secret')).toBe(false);
  });
  it('shows an explicit connection failure rather than a demo fallback', async () => {
    vi.mocked(call).mockRejectedValue({ code: 'backend_unavailable' });
    render(<App />); await screen.findByRole('alert');
    expect(screen.getByText(fr.backendHelp)).toBeTruthy();
    expect(screen.queryByText('Projet Atlas')).toBeNull();
  });
  it('treats project names as plain text', async () => {
    const value = '<img src=x onerror="alert(1)">'; data.projects[0].name = value;
    render(<App />); await screen.findByText(value);
    expect(document.querySelector('img[src=x]')).toBeNull();
  });
  it('keeps FR and EN translation contracts aligned', () => {
    function leaves(value: unknown, prefix = ''): string[] {
      if (typeof value === 'string') { expect(value.trim().length).toBeGreaterThan(0); return [prefix]; }
      return Object.entries(value as Record<string, unknown>).flatMap(([key, child]) => leaves(child, `${prefix}.${key}`)).sort();
    }
    expect(leaves(fr)).toEqual(leaves(en));
    expect(Object.keys(fr).sort()).toEqual(Object.keys(en).sort());
    expect(Object.keys(fr.errors).sort()).toEqual(Object.keys(en.errors).sort());
    expect(Object.keys(fr.smart).sort()).toEqual(Object.keys(en.smart).sort());
    expect(Object.keys(fr.smartLabels).sort()).toEqual(Object.keys(en.smartLabels).sort());
    expect(Object.keys(fr.smartErrors).sort()).toEqual(Object.keys(en.smartErrors).sort());
    expect(Object.keys(fr.agent).sort()).toEqual(Object.keys(en.agent).sort());
  });
});
