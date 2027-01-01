import { useCallback, useEffect, useState } from 'react';
import { LayoutDashboard, FolderGit2, GitBranch, History, HardDrive, Settings, FolderOpen, Menu, RefreshCw, ScanLine, Upload, Plus, ShieldCheck, AlertTriangle, ArrowLeft, CheckCircle2, Info, X } from 'lucide-react';
import { Button } from './components/ui/button';
import { Modal } from './components/ui/dialog';
import { Badge, DetailPanel, Mark, ProjectList, SearchField, SettingsPanel, StateBadge, StorageCard, StoragePanel, VersionList, modeLabel,projectState as evidenceState } from './components/panels';
import { DEFAULT_VAULT, LeftOutNotice, NewDisks, StatusCard, Steps, VaultSelect, diskKey, diskName, mountedVolume } from './components/easy';
import { call, apiError } from './lib/api';
import type { Action, Detail, Plan, Project, Route, Snapshot, Version } from './lib/types';
import { chosenLanguage, chosenTheme, systemLanguage, useSystemTheme } from './lib/system';
import { shortPath, time } from './lib/utils';
import { dictionaries, errorText } from './i18n';
import { useDesktop } from './store';

interface FormState { kind: 'add' | 'initialize' | 'restore' | 'rename' | 'policy' | 'save'; mount?: string; version?: Version; project?: Project }
const navigation = [ ['overview', LayoutDashboard], ['projects', FolderGit2], ['history', History], ['storage', HardDrive], ['settings', Settings] ] as const;

export default function App() {
  const state = useDesktop(), prefs = state.snapshot?.preferences;
  const system = { language: systemLanguage(state.snapshot?.system_language), theme: useSystemTheme() };
  const language = chosenLanguage(prefs, system.language), theme = chosenTheme(prefs, system.theme);
  // Screens receive the resolved language; only the settings page needs to know about "auto".
  const data = state.snapshot && { ...state.snapshot, preferences: { ...state.snapshot.preferences, language } };
  const t = dictionaries[language];
  const [menu, setMenu] = useState(false), [collapsed, setCollapsed] = useState(false);
  const [narrow, setNarrow] = useState(() => window.innerWidth <= 700);
  const [plan, setPlan] = useState<Plan | null>(null), [form, setForm] = useState<FormState | null>(null);
  const [name, setName] = useState(''), [path, setPath] = useState(''), [tab, setTab] = useState('changes'), [diff, setDiff] = useState<string | null>(null);
  const [stopRequested, setStopRequested] = useState(false);
  const [mode,setMode] = useState<Project['mode']>('git'), [exclusions,setExclusions] = useState('.git');
  const [message,setMessage] = useState(''),[password,setPassword] = useState(''),[recoveryAck,setRecoveryAck] = useState(false);
  const [sensitiveAck, setSensitiveAck] = useState(false), [shownCommit, setShownCommit] = useState('');
  const [repoStats,setRepoStats] = useState<Record<string,number>>({});
  const parsedExclusions = () => exclusions.split(/\r?\n/).filter((line) => line.length > 0);
  const reload = useCallback(async () => {
    const snapshot = await call<Snapshot>({ op: 'snapshot' });
    const before = useDesktop.getState();
    // Keep the chosen disk; if it is unplugged, prefer one that is plugged in.
    const chosen = snapshot.vaults.find((v) => v.id === before.vaultId);
    const present = snapshot.vaults.find((v) => mountedVolume(snapshot, v));
    useDesktop.setState({ snapshot, vaultId: (chosen && (mountedVolume(snapshot, chosen) || !present) ? chosen : present ?? snapshot.vaults[0])?.id ?? '' });
    if (before.selected && (before.route === 'detail' || before.route === 'history')) {
      const detail = await call<Detail>({ op: 'details', project_id: before.selected });
      useDesktop.setState({ detail });
    }
  }, []);
  const run = useCallback(async <T,>(label: string, action: () => Promise<T>, refresh = true): Promise<T | undefined> => {
    useDesktop.setState({ busy: label, error: null, notice: '' });
    try { const result = await action(); if (refresh) await reload(); return result; }
    catch (error) { useDesktop.setState({ error: apiError(error) }); try { if (refresh) await reload(); } catch { /* Keep the original explicit failure. */ } return undefined; }
    finally { useDesktop.setState({ busy: null }); }
  }, [reload]);
  useEffect(() => { void run('loading', reload, false); }, [run, reload]);
  useEffect(() => {
    // Looks at mounted disks only while the window is visible and idle.
    let active = true, pending = false;
    const watch = async () => {
      const before = useDesktop.getState();
      if (pending || document.hidden || before.busy || !before.snapshot) return;
      pending = true;
      try {
        const seen = await call<Pick<Snapshot, 'volumes' | 'drive_error'>>({ op: 'disks' });
        const now = useDesktop.getState();
        if (!active || now.busy || !now.snapshot || seen.drive_error || diskKey(seen.volumes) === diskKey(now.snapshot.volumes)) return;
        const known = new Set(now.snapshot.volumes.map((v) => v.drive.volume_id));
        const added = seen.volumes.some((v) => v.drive.external && !known.has(v.drive.volume_id));
        const left = new Set(seen.volumes.map((v) => v.drive.volume_id));
        const removed = now.snapshot.volumes.some((v) => v.drive.external && !left.has(v.drive.volume_id));
        await reload();
        if (active && (added || removed)) useDesktop.setState({ notice: added ? 'diskSeen' : 'diskGone' });
      } catch { /* The next look, or the refresh button, reports a lasting problem. */ }
      finally { pending = false; }
    };
    const timer = window.setInterval(() => { void watch(); }, 3000);
    return () => { active = false; window.clearInterval(timer); };
  }, [reload]);
  useEffect(() => { const resize = () => setNarrow(window.innerWidth <= 700); window.addEventListener('resize', resize); return () => window.removeEventListener('resize', resize); }, []);
  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dataset.theme = theme;
  }, [language, theme]);
  const active = data?.projects.filter((p) => !p.archived) ?? [];
  const projectState = (project: Project, snapshot: Snapshot) => evidenceState(project, snapshot, state.vaultId);
  const busy = !!state.busy;
  function navigate(route: Route) { useDesktop.setState({ route, error: null, notice: '' }); setMenu(false); setMessage(''); window.scrollTo(0, 0); }
  async function loadProject(project: Project, route: Route = 'detail') {
    useDesktop.setState({ route, selected: project.id, detail: null }); setTab('changes'); setDiff(null); setShownCommit(''); setMenu(false);
    window.scrollTo(0, 0);
    await run('loading', async () => { const detail = await call<Detail>({ op: 'details', project_id: project.id }); useDesktop.setState({ detail }); }, false);
  }
  async function prepare(action: Action) {
    const preparedAction=action.kind==='sync'?{...action,message}:action;
    const result = await run('loading', () => call<Plan>({ op: 'plan', action:preparedAction }), false);
    if (result) { setStopRequested(false); setSensitiveAck(false); setPassword(''); setRecoveryAck(false); setPlan(result); }
  }
  function scan(ids: string[]) {
    void run('scan', async () => {
      const response = await call<{ results: { error?: { code: string } }[]; cancelled: boolean }>({ op: 'scan', project_ids: ids });
      const error = response.results.find((r) => r.error)?.error;
      if (error) throw error;
      return response;
    });
  }
  async function browse() {
    if (!form) return;
    const restoring = form.kind === 'restore', title = restoring ? t.easy.pickParent : t.easy.pickProject;
    const chosen = await run('loading', () => call<{ path: string | null }>({ op: 'pick_folder', title }), false);
    if (!chosen?.path) return;
    const folder = chosen.path.replace(/\/+$/, '');
    if (restoring) setPath(`${folder}/${(data?.projects.find((p) => p.id === form.version?.project_id)?.name ?? 'projet').replace(/[/\\]/g, '-')}-${t.easy.restoredSuffix}`);
    else { setPath(folder); if (!name.trim()) setName(folder.split('/').pop() ?? ''); }
  }
  function openForm(value: FormState) { useDesktop.setState({ error: null }); setName(value.kind === 'rename' ? state.detail?.project.name ?? '' : value.kind === 'initialize' ? DEFAULT_VAULT : ''); setPath(''); setMode('git'); setExclusions(value.kind === 'policy' ? state.detail?.project.exclusions?.join('\n') ?? '' : '.git'); setForm(value); }
  async function submitForm(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault(); if (!form) return;
    if (form.kind === 'add' && mode !== 'git') { setForm(null); await prepare({kind:'register',name,path,mode,exclusions:parsedExclusions()}); }
    else if (form.kind === 'add') {
      const result = await run('loading', async () => {
        try { return await call<Project | null>({ op: 'add_project', name, path }) ?? 'added'; }
        catch (error) { if (apiError(error).code === 'not_a_repository') return 'new'; throw error; }
      });
      if (!result) return;
      setForm(null);
      if (result === 'new') await prepare({ kind: 'create_repo', name, path, message: t.easy.firstVersion });
    }
    else if (form.kind === 'save') { const vault = data?.vaults.find((v) => v.id === state.vaultId); setForm(null); if (form.project) await prepare({ kind: 'commit', project_id: form.project.id, message: name, vault_id: data && mountedVolume(data, vault) && vault ? vault.id : null }); }
    else if (form.kind === 'rename') { const result = await run('loading', () => call<Project>({ op: 'rename', project_id: state.selected, name })); if (result) setForm(null); }
    else if (form.kind === 'policy') { setForm(null); await prepare({kind:'policy',project_id:state.selected,exclusions:parsedExclusions()}); }
    else { const action: Action = form.kind === 'initialize' ? { kind: 'initialize', mount: form.mount ?? '', name } : { kind: 'restore', version_id: form.version?.id ?? '', target: path }; setForm(null); await prepare(action); }
  }
  /** Same plan again, with the refused shortcuts left out. Nothing is registered yet. */
  async function excludeLinks() {
    if (!plan) return;
    const { kind, links = [], exclusions = [], name: title = '', target = '', mode: chosen = 'snapshot', project } = plan.preview;
    const all = [...exclusions, ...links];
    await prepare(kind === 'policy' && project ? { kind, project_id: project.id, exclusions: all } : { kind: 'register', name: title, path: target, mode: chosen, exclusions: all });
  }
  async function applyPlan() {
    if (!plan) return;
    const credential=password;setPassword('');
    const kind = plan.preview.kind;
    const result = await run('running', () => call<{ results?: { error?: { code: string } }[]; cancelled?: boolean }>(plan.preview.kind === 'setup_snapshots' ? {op:'apply_secret',plan_id:plan.id,password:credential,recovery_ack:recoveryAck} : { op: 'apply', plan_id: plan.id }));
    setPlan(null);
    if (result) {
      const error = result.results?.find((r) => r.error)?.error;
      useDesktop.setState({ error: error ?? null, notice: error ? kind === 'commit' ? 'recordedNotCopied' : 'partialResult' : kind === 'commit' ? result.results?.length ? 'recordedAndCopied' : 'recordedOnly' : result.cancelled ? 'stopRequested' : 'completed' });
    }
  }
  function closePlan() { if (busy || !plan) return; const id = plan.id; setPlan(null); setPassword(''); setRecoveryAck(false); void run('loading', () => call({ op: 'discard', plan_id: id }), false); }
  function requestStop() { void call<{ requested: boolean }>({ op: 'cancel' }).then((result) => setStopRequested(result.requested)).catch((error: unknown) => useDesktop.setState({ error: apiError(error) })); }
  function syncProject(project: Project) { if (state.vaultId) void prepare({ kind: 'sync', projects: [project.id], vault_id: state.vaultId,message }); }
  const verifyVersion=(version:Version)=>{void prepare({kind:'verify',version_id:version.id});};
  const saveProject = (project: Project) => openForm({ kind: 'save', project });
  const vault = data?.vaults.find((v) => v.id === state.vaultId), mounted = !!data && !!mountedVolume(data, vault);
  const states = data ? active.map((p) => projectState(p, data)) : [], count = (...names: string[]) => states.filter((s) => names.includes(s)).length;
  const counts = { total: active.length, todo: count('unbacked', 'dirty'), unknown: count('unscanned'), safe: count('verified') };
  const chooseVault = (vaultId: string) => useDesktop.setState({ vaultId });
  const setupLeft = !!data && (!data.vaults.length || !active.length);
  const shown = state.route === 'detail' ? state.detail : null;
  const shownState = shown && data && !shown.project.archived ? projectState(shown.project, data) : null;
  const interrupted = data?.jobs.filter((job) => ['partial', 'running'].includes(job.state)) ?? [];
  const jobs = state.route === 'overview' ? interrupted : data?.jobs ?? [];
  const pageHelp = state.route === 'detail' ? shown && shortPath(shown.project.path) : state.route === 'history' ? t.historyHelp : state.route === 'storage' ? t.storageHelp : t.pageHelp[state.route];
  const mainTitle = state.route === 'detail' ? state.detail?.project.name ?? t.nav.detail : t.nav[state.route];
  const scanAll = <Button variant={mounted && !counts.todo && counts.unknown && state.route === 'overview' ? undefined : 'outline'} disabled={busy || active.length > 100} onClick={() => scan(active.map((p) => p.id))}><ScanLine aria-hidden="true" />{t.scanAll}</Button>;
  const syncAll = <Button variant={counts.todo && state.route === 'overview' ? undefined : 'outline'} disabled={busy || !mounted || active.length > 100} title={mounted ? undefined : t.ui.status.unplugged} onClick={() => { void prepare({ kind: 'sync', projects: active.map((p) => p.id), vault_id: state.vaultId }); }}><Upload aria-hidden="true" />{t.syncAll}</Button>;
  const empty = <section className="card empty-state"><FolderGit2 aria-hidden="true" /><h2>{t.emptyTitle}</h2><p className="muted">{t.emptyHelp}</p><Button onClick={() => openForm({ kind: 'add' })} disabled={busy}><Plus aria-hidden="true" />{t.add}</Button></section>;
  const projectList = data && <ProjectList data={data} vaultId={state.vaultId} query={state.query} t={t} busy={busy} onOpen={(p) => { void loadProject(p); }} onScan={(p) => scan([p.id])} onSync={syncProject} onSave={saveProject} />;
  return <div className={`shell ${data?.preferences.compact ? 'compact' : ''}`} data-nav-collapsed={collapsed}>
    <a className="skip-link" href="#main" onClick={(event) => { event.preventDefault(); document.getElementById('main')?.focus(); }}>{t.skipContent}</a>
    <aside className={`sidebar ${menu ? 'is-open' : ''}`}><div className="brand"><Mark /><div><strong>WeKa</strong><span>{t.tagline}</span></div></div><nav aria-label={t.navigation}>{navigation.map(([route, Icon]) => <button key={route} aria-label={t.nav[route]} aria-current={state.route === route || route === 'projects' && state.route === 'detail' || route === 'settings' && state.route === 'mcp' ? 'page' : undefined} onClick={() => navigate(route)}><Icon aria-hidden="true" /><span className="nav-label">{t.nav[route]}</span></button>)}</nav><div className="sidebar-footer"><ShieldCheck aria-hidden="true" /><span>{t.local}</span></div></aside>
    <div className="workspace"><header className="topbar"><Button variant="ghost" size="icon" aria-label={t.navigation} aria-expanded={narrow ? menu : !collapsed} onClick={() => { if (narrow) setMenu(!menu); else setCollapsed(!collapsed); }}><Menu aria-hidden="true" /></Button><div className="mobile-brand"><Mark /><strong>WeKa</strong></div>{data && <button className="disk-pill" data-on={mounted} onClick={() => navigate('storage')}><HardDrive aria-hidden="true" /><span>{vault ? `${diskName(vault.drive)} · ${mounted ? t.ui.plugged : t.easy.unplugged}` : t.noVault}</span></button>}<Button variant="outline" size="sm" onClick={() => { void run('loading', reload, false); }} disabled={busy}><RefreshCw aria-hidden="true" />{t.refresh}</Button></header>
      <main id="main" tabIndex={-1}><div className="page-heading"><div>
        {state.route === 'detail' && <Button variant="ghost" size="sm" className="back" onClick={() => navigate('projects')}><ArrowLeft aria-hidden="true" />{t.ui.back}</Button>}
        {state.route === 'mcp' && <Button variant="ghost" size="sm" className="back" onClick={() => navigate('settings')}><ArrowLeft aria-hidden="true" />{t.ui.backSettings}</Button>}
        <h1>{mainTitle}</h1><p className="muted path">{pageHelp}</p>
        {shown && <div className="row wrap" style={{ marginTop: 10 }}>{shownState ? <StateBadge state={shownState} mode={shown.project.mode} t={t} /> : <StateBadge state="archived" t={t} />}{shown.scan?.branch && <Badge><GitBranch aria-hidden="true" />{shown.scan.branch}</Badge>}{shown.project.mode !== 'git' && <Badge>{modeLabel(t, shown.project.mode)}</Badge>}</div>}</div>
        {data && ['overview', 'projects'].includes(state.route) && <Button variant={state.route === 'projects' ? undefined : 'outline'} disabled={busy} onClick={() => openForm({ kind: 'add' })}><Plus aria-hidden="true" />{t.add}</Button>}
        {shown && shownState && (shown.project.mode === 'git' && shown.working_total ? <Button disabled={busy} onClick={() => saveProject(shown.project)}>{t.easy.save}</Button> : <Button variant={shownState === 'verified' ? 'outline' : undefined} disabled={busy || !mounted} title={mounted ? undefined : t.ui.status.unplugged} onClick={() => syncProject(shown.project)}><Upload aria-hidden="true" />{shown.project.mode === 'git' ? t.sync : t.smart.sync}</Button>)}</div>
        {data?.fixture && <p className="notice fixture" role="status">{t.fixture}</p>}
        {data?.drive_error && <p className="notice error" role="alert">{t.driveUnavailable} · {t.technical}: {data.drive_error.code}</p>}
        {!data && !state.error && <div aria-hidden="true"><div className="card skeleton" /><div className="card skeleton" /></div>}
        {data && <>
          {state.route === 'projects' && active.some((p) => p.mode !== 'git') && <label className="version-message">{t.smart.message}<input value={message} maxLength={1024} onChange={(e)=>setMessage(e.target.value)} disabled={busy} /><span className="small muted">{t.smart.messageHelp}</span></label>}
          {state.route === 'overview' && <><Steps data={data} vaultId={state.vaultId} busy={busy} t={t} onStorage={() => navigate('storage')} onAdd={() => openForm({ kind: 'add' })} /><NewDisks data={data} busy={busy} t={t} onUse={(mount) => { void prepare({ kind: 'initialize', mount, name: DEFAULT_VAULT }); }} />
            <div className="home-grid">{!setupLeft && <StatusCard counts={counts} vault={!!vault} mounted={mounted} t={t}>{syncAll}{scanAll}</StatusCard>}<StorageCard data={data} vaultId={state.vaultId} t={t} busy={busy} onVault={chooseVault} /></div></>}
          {(state.route === 'overview' || state.route === 'projects') && (!active.length ? state.route === 'projects' && empty : <section className="card projects-card"><div className="row between wrap"><h2>{t.allProjects} ({active.length})</h2>{(state.route === 'projects' || setupLeft) && <div className="row wrap">{scanAll}{syncAll}</div>}</div><div className="toolbar"><SearchField value={state.query} onChange={(query) => useDesktop.setState({ query })} label={t.search} />{state.route === 'projects' && <VaultSelect data={data} value={state.vaultId} busy={busy} t={t} onChange={chooseVault} />}</div>{projectList}</section>)}
          {shown?.project.mode === 'git' && !!shown.working_total && <p className="notice warning"><AlertTriangle aria-hidden="true" />{t.easy.pendingHelp}</p>}
          {state.route === 'detail' && state.detail && <DetailPanel shownCommit={shownCommit} onFile={(path) => { void run('loading', async () => { const result = await call<{ text: string }>({ op: 'file', project_id: state.selected, path }); setDiff(result.text); }, false); }} onCommit={(commit) => { void run('loading', async () => { const result = await call<{ text: string }>({ op: 'commit_diff', project_id: state.selected, commit }); setShownCommit(commit); setDiff(result.text); }, false); }} detail={state.detail} data={data} tab={tab} setTab={(value) => { setTab(value); setDiff(null); setShownCommit(''); }} diff={diff} t={t} busy={busy} onDiff={(path) => { void run('loading', async () => { const result = await call<{ text: string }>({ op: 'diff', project_id: state.selected, path }); setDiff(result.text); }, false); }} onRestore={(version) => openForm({ kind: 'restore', version })} onRename={() => openForm({ kind: 'rename' })} onArchive={() => { void prepare({ kind: 'archive', project_id: state.selected }); }} onPolicy={() => openForm({kind:'policy'})} onVerify={verifyVersion} />}
          {state.route === 'history' && <><label>{t.historyProject}<select value={state.selected} disabled={busy} onChange={(e) => { const project = data.projects.find((p) => p.id === e.target.value); if (project) void loadProject(project, 'history'); else useDesktop.setState({ selected: '', detail: null }); }}><option value="">{t.latestPerProject}</option>{data.projects.map((p) => <option key={p.id} value={p.id}>{p.name}{p.archived ? ` · ${t.archived}` : ''}</option>)}</select></label>{!state.selected && <p className="small muted">{t.latestHelp}</p>}<section className="card"><VersionList versions={state.selected ? state.detail?.versions ?? [] : data.versions} data={data} t={t} busy={busy} onRestore={(version) => openForm({ kind: 'restore', version })} onVerify={verifyVersion} /></section></>}
          {state.route === 'storage' && <StoragePanel data={data} t={t} busy={busy} onInitialize={(mount) => openForm({ kind: 'initialize', mount })} onSign={(vault) => { void prepare({ kind: 'sign', vault_id: vault.id }); }} onSetup={(vault) => { void prepare({kind:'setup_snapshots',vault_id:vault.id}); }} onStats={(vault) => { void run('loading',async()=>{const stats=await call<{physical_bytes:number}>({op:'storage_stats',vault_id:vault.id});setRepoStats((old)=>({...old,[vault.id]:stats.physical_bytes}));},false); }} stats={repoStats} />}
          {state.route === 'mcp' && <section className="card stack"><h2>{t.agent.title}</h2><p className="notice">{t.agent.status}</p><p>{t.agent.help}</p><h3>{t.agent.readTools}</h3><pre className="diff" tabIndex={0}>list_projects · get_project_status · list_versions · get_job_status</pre><h3>{t.agent.writeTools}</h3><pre className="diff" tabIndex={0}>plan_sync · plan_restore · plan_verify · get_plan_status{`\n`}sync_project · sync_all_projects · restore_version · verify_backup</pre><p>{t.agent.example}</p><pre className="diff" tabIndex={0}>{'weka-mcp --data-dir /ABSOLUTE/CATALOGUE --allow-project PROJECT_UUID'}</pre><p>{t.agent.approval}</p><pre className="diff" tabIndex={0}>{'weka --data-dir /ABSOLUTE/CATALOGUE agent-plan show PLAN_UUID\nweka --data-dir /ABSOLUTE/CATALOGUE agent-plan approve PLAN_UUID'}</pre><p className="muted">{t.agent.privacy}</p><p className="muted">{t.agent.logs}</p></section>}
          {state.route === 'settings' && <SettingsPanel onAgents={() => navigate('mcp')} prefs={prefs ?? data.preferences} system={system} version={data.version} t={t} busy={busy} onChange={(preferences) => { void run('loading', () => call({ op: 'preferences', preferences })); }} />}
          {(state.route === 'history' || state.route === 'overview' && !!jobs.length) && <section className="card journal"><h2>{state.route === 'overview' ? t.ui.toFinish : t.journal}</h2><p className="small muted">{state.route === 'overview' ? t.ui.toFinishHelp : t.journalHelp}</p>{!jobs.length && <p>{t.nothing}</p>}{jobs.slice(0, 20).map((job) => <div className="row between wrap journal-row" key={job.id}><span>{data.projects.find((p) => p.id === job.version.project_id)?.name ?? job.version.project_id}</span><div className="row wrap"><StateBadge state={job.state} mode={job.version.mode} t={t} />{job.version.mode && job.version.mode !== 'git' && ['partial','running'].includes(job.state) && <Button variant="outline" size="sm" disabled={busy} onClick={()=>{void prepare({kind:'resume',job_id:job.id});}}>{t.smart.resume}</Button>}</div></div>)}</section>}
        </>}
        <footer className="page-footer"><ShieldCheck aria-hidden="true" />{t.experimental}</footer>
      </main>
    </div>
    <div className="toasts">
      {state.error && !form && <section className="notice error" role="alert"><AlertTriangle aria-hidden="true" /><div><strong>{t.errorTitle}</strong><p>{errorText(t, state.error.code)}</p>{state.error.code === 'backend_unavailable' && <p>{t.backendHelp}</p>}<small className="muted">{t.technical}: <code>{state.error.code}</code></small></div>{!busy && !data && <Button variant="outline" size="sm" onClick={() => { void run('loading', reload, false); }}>{t.retry}</Button>}{!!data && <Button variant="ghost" size="icon" aria-label={t.close} onClick={() => useDesktop.setState({ error: null })}><X aria-hidden="true" /></Button>}</section>}
      {state.notice && <div className={`notice ${['completed', 'recordedAndCopied', 'diskSeen'].includes(state.notice) ? 'success' : ['partialResult', 'recordedNotCopied'].includes(state.notice) ? 'warning' : ''}`} role="status">{['completed', 'recordedAndCopied', 'diskSeen'].includes(state.notice) ? <CheckCircle2 aria-hidden="true" /> : <Info aria-hidden="true" />}<span className="grow">{t[state.notice as 'completed' | 'partialResult' | 'stopRequested' | 'diskSeen' | 'diskGone' | 'recordedOnly' | 'recordedAndCopied' | 'recordedNotCopied']}</span><Button variant="ghost" size="icon" aria-label={t.close} onClick={() => useDesktop.setState({ notice: '' })}><X aria-hidden="true" /></Button></div>}
      {busy && <div className="notice task-status" role="status" aria-live="polite"><span className="spinner" aria-hidden="true" /><span className="grow">{state.busy === 'running' ? t.operationRunning : state.busy === 'scan' ? t.scanAll : t.loading}</span>{state.busy === 'scan' && <Button variant="outline" size="sm" disabled={stopRequested} onClick={requestStop}>{stopRequested ? t.stopRequested : t.stopQueue}</Button>}</div>}
    </div>
    <Modal open={!!form} title={form?.kind === 'initialize' ? t.initialize : form?.kind === 'restore' ? t.restoreTitle : form?.kind === 'rename' ? t.rename : form?.kind === 'policy' ? t.smart.policyTitle : form?.kind === 'save' ? t.easy.save : t.add} description={form?.kind === 'initialize' ? t.vaultHelp : form?.kind === 'restore' ? t.restoreHelp : form?.kind === 'policy' ? t.smart.exclusionHelp : form?.kind === 'save' ? t.easy.saveHelp : form?.kind === 'rename' ? t.easy.renameHelp : t.smart.noGit} closeLabel={t.close} onClose={() => setForm(null)} locked={busy}>
      <form className="stack" onSubmit={(event) => { void submitForm(event); }}>
        {(form?.kind === 'add' || form?.kind === 'restore') && <div className="stack" style={{ gap: '.45rem' }}><label htmlFor="form-path">{form.kind === 'restore' ? t.restoreTarget : t.path}</label><div className="path-field"><input id="form-path" name="path" value={path} maxLength={4096} required onChange={(e) => setPath(e.target.value)} spellCheck={false} /><Button type="button" variant="outline" disabled={busy} onClick={() => { void browse(); }}><FolderOpen aria-hidden="true" />{t.easy.browse}</Button></div></div>}
        {form?.kind !== 'restore' && form?.kind !== 'policy' && <label>{form?.kind === 'initialize' ? t.vaultName : form?.kind === 'save' ? t.easy.saveMessage : t.name}<input name="name" value={name} placeholder={form?.kind === 'save' ? t.easy.saveExample : undefined} maxLength={form?.kind === 'initialize' ? 80 : 200} required onChange={(e) => setName(e.target.value)} /></label>}
        {form?.kind === 'add' && <details><summary>{t.ui.advanced}</summary><div className="stack"><label>{t.mode}<select aria-label={t.mode} value={mode} onChange={(e)=>setMode(e.target.value as Project['mode'])}><option value="git">{t.smart.modeGit}</option><option value="snapshot">{t.smart.modeSnapshot}</option><option value="hybrid">{t.smart.modeHybrid}</option></select></label><p className="small muted">{t.smart.modes}</p></div></details>}
        {(form?.kind === 'policy' || form?.kind === 'add' && mode !== 'git') && <><label htmlFor="snapshot-exclusions">{t.smart.exclusions}</label><textarea id="snapshot-exclusions" value={exclusions} onChange={(e)=>setExclusions(e.target.value)} rows={4} spellCheck={false} />{form.kind === 'add' && <p className="small muted">{t.smart.exclusionHelp}</p>}</>}
        {form?.mount && <p className="path muted">{form.mount}</p>}
        <div className="modal-actions"><Button type="button" variant="outline" onClick={() => setForm(null)} disabled={busy}>{t.cancel}</Button><Button type="submit" disabled={busy}>{form?.kind === 'restore' || form?.kind === 'initialize' || form?.kind === 'policy' || form?.kind === 'save' || form?.kind === 'add' && mode !== 'git' ? t.review : t.submit}</Button></div>
      </form>
      {form && state.error && <p className="notice error" role="alert">{errorText(t, state.error.code)} · {state.error.code}</p>}
    </Modal>
    <Modal open={!!plan} title={t.planTitle} description={t.planHelp} closeLabel={t.close} onClose={closePlan} locked={busy}>
      {plan && <>
        <h3>{plan.preview.kind === 'sync' ? t.planSync : plan.preview.kind === 'create_repo' ? t.easy.planCreate : plan.preview.kind === 'commit' ? plan.preview.vault ? t.easy.planCommitCopy : t.easy.planCommit : plan.preview.kind === 'sign' ? t.easy.planSign : plan.preview.kind === 'initialize' ? t.planInitialize : plan.preview.kind === 'restore' ? t.planRestore : plan.preview.kind === 'register' ? t.smart.register : plan.preview.kind === 'setup_snapshots' ? t.smart.setupTitle : plan.preview.kind === 'policy' ? t.smart.policyTitle : plan.preview.kind === 'resume' ? t.smart.resumeTitle : plan.preview.kind === 'verify' ? t.smart.verifyTitle : t.planArchive}</h3>
        {plan.preview.catalogue_format_upgrade && <p className="notice">{t.smart.upgrade}</p>}
        {plan.preview.projects?.map((p) => <div className="plan-project" key={p.id}><strong>{p.name}</strong><p className="path small">{p.path}</p><code className="commit">{p.mode === 'git' || !p.mode ? t.commit : t.smart.fingerprint}: {p.head}</code><pre>{p.exclusions?.join('\n')}</pre><LeftOutNotice t={t} language={language} value={p.left_out} /></div>)}
        <LeftOutNotice t={t} language={language} value={plan.preview.left_out} />
        {!!plan.preview.links?.length && !busy && <div className="notice error"><AlertTriangle aria-hidden="true" /><div><strong>{t.easy.links}</strong><p className="path">{plan.preview.links.slice(0, 20).join(', ')}{plan.preview.links.length > 20 && ` … (${plan.preview.links.length})`}</p><p className="small">{t.easy.linksHelp}</p><Button size="sm" onClick={() => { void excludeLinks(); }}>{t.easy.linksExclude}</Button></div></div>}
        {['create_repo', 'commit'].includes(plan.preview.kind) && <><p><strong>« {plan.preview.message} »</strong> · {plan.preview.files_total} {t.easy.filesCount}</p>
          {!!plan.preview.changes?.length && <ul className="plan-files small">{plan.preview.changes.map((change) => <li className="path" key={change.path}>{t[change.kind as 'added' | 'modified' | 'deleted'] ?? t.modified} — {change.path}</li>)}</ul>}
          {!!plan.preview.ignored?.length && <p className="small muted path">{t.easy.ignored} {plan.preview.ignored.join(', ')}</p>}
          {!!plan.preview.sensitive?.length && <div className="notice error"><AlertTriangle aria-hidden="true" /><div><strong>{t.easy.sensitive}</strong><p className="path">{plan.preview.sensitive.join(', ')}</p><label className="checkbox"><input type="checkbox" checked={sensitiveAck} onChange={(e) => setSensitiveAck(e.target.checked)} />{t.easy.sensitiveAck}</label></div></div>}</>}
        {plan.preview.kind === 'sign' && <p>{t.easy.signHelp}</p>}
        <p className="path"><strong>{plan.preview.kind === 'commit' || plan.preview.kind === 'create_repo' ? t.easy.folder : t.target}: </strong>{plan.preview.target ?? plan.preview.vault?.path ?? plan.preview.project?.path}</p>
        {plan.preview.mode && <span className="badge">{modeLabel(t,plan.preview.mode)}</span>}
        {plan.preview.exclusions && <pre className="diff">{plan.preview.exclusions.join('\n')}</pre>}
        {plan.preview.version && <code className="commit">{plan.preview.version.git_commit_id || plan.preview.version.kopia_snapshot_id}</code>}
        {plan.preview.kind === 'setup_snapshots' && !busy && <section className="stack"><p className="notice">{t.smart.setupWarning}</p><label>{t.smart.password}<input type="password" value={password} onChange={(e)=>setPassword(e.target.value)} minLength={12} maxLength={1024} autoComplete="off" /></label><label className="checkbox"><input type="checkbox" checked={recoveryAck} onChange={(e)=>setRecoveryAck(e.target.checked)} />{t.smart.recoveryAck}</label></section>}
        <p className="small muted">{t.expires} {time(plan.expires_at_ms, language)}</p>
        {busy && <p role="status">{t.operationRunning}</p>}
        <div className="modal-actions">{busy ? plan.preview.kind === 'sync' && <Button variant="outline" onClick={requestStop} disabled={stopRequested}>{stopRequested ? t.stopRequested : t.stopQueue}</Button> : <><Button variant="outline" onClick={closePlan} autoFocus>{t.cancel}</Button><Button data-confirm variant={plan.preview.kind === 'archive' ? 'destructive' : undefined} disabled={plan.preview.kind === 'setup_snapshots' && (password.length < 12 || !recoveryAck) || !!plan.preview.sensitive?.length && !sensitiveAck || !!plan.preview.links?.length} onClick={() => { void applyPlan(); }}>{t.ui.confirm[plan.preview.kind as keyof typeof t.ui.confirm] ?? t.confirm}</Button></>}</div>
      </>}
    </Modal>
  </div>;
}
