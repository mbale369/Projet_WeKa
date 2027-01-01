import { useMemo } from 'react';
import { CheckCircle2, ChevronRight, Circle, FolderGit2, HardDrive, History, Plus, Search, ShieldCheck, Archive, FileText, AlertTriangle } from 'lucide-react';
import type { Change, Detail, Language, Preferences, Project, Snapshot, Theme, Vault, Version } from '../lib/types';
import { errorText, type Dictionary } from '../i18n';
import { Button } from './ui/button';
import { date, shortPath, size } from '../lib/utils';
import { Commits, SignatureBadge, VaultSelect, XrayDisk, careful, diskName, formatName, mountedVolume, plugged } from './easy';
import notices from '../../THIRD_PARTY_NOTICES.md?raw';
/** Small version of icons/mark.svg: stacked folders carrying the W of WeKa. */
export function Mark() { return <svg viewBox="0 0 48 48" width="34" height="34" aria-hidden="true"><path d="M8 6q0-3 3-3h8q1.500 0 2.200 1.200l1.200 1.800H37q3 0 3 3v13q0 3-3 3H11q-3 0-3-3z" fill="var(--mark-back)" /><path d="M5.5 11q0-3 3-3h10q1.500 0 2.200 1.200l1.200 1.800H39.5q3 0 3 3v15q0 3-3 3H8.5q-3 0-3-3z" fill="var(--mark-middle)" /><path d="M3 16.5q0-3 3-3h11q1.500 0 2.200 1.200l1.200 1.800H42q3 0 3 3v22q0 3-3 3H6q-3 0-3-3z" fill="var(--mark-front)" /><path d="M12.500 22.500 17 35l7-9.500 7 9.500 4.500-12.500" fill="none" stroke="var(--mark-ink)" strokeWidth="4.600" strokeLinecap="round" strokeLinejoin="round" /></svg>; }
export function Badge({ tone = 'muted', children }: { tone?: string; children: React.ReactNode }) { return <span className="badge" data-tone={tone}>{children}</span>; }
export function projectState(p: Project, data: Snapshot, vaultId?: string) {
  const cached = data.scans[p.id];
  if (p.archived) return 'archived';
  if (!cached) return 'unscanned';
  if ((cached.total_changes ?? cached.scan.changes.length) > 0) return p.mode === 'git' ? 'dirty' : 'unbacked';
  const version = data.versions.find((v) => v.project_id === p.id && (v.mode ?? 'git') === p.mode && v.state === 'verified' && (!vaultId || v.vault_id === vaultId));
  if (p.mode === 'snapshot') return version?.source_stamp?.metadata_digest === cached.scan.head ? 'verified' : 'unbacked';
  if (p.mode === 'hybrid') return version && `${version.git_commit_id}:${version.source_stamp?.metadata_digest}` === cached.scan.head ? 'verified' : 'unbacked';
  return version?.git_commit_id === cached.scan.head ? 'verified' : 'unbacked';
}
export function StateBadge({ state, t, mode = 'git' }: { state: string; t: Dictionary; mode?: Project['mode'] }) {
  const text = mode !== 'git' && state === 'verified' ? t.smart.versionVerified : mode !== 'git' && state === 'unbacked' ? t.smart.versionPending : t[state as keyof Dictionary];
  return <Badge tone={state === 'verified' ? 'success' : ['dirty', 'unbacked', 'partial'].includes(state) ? 'warning' : ['failed'].includes(state) ? 'danger' : 'muted'}>
    {state === 'verified' ? <CheckCircle2 aria-hidden="true" /> : ['partial', 'dirty', 'failed'].includes(state) ? <AlertTriangle aria-hidden="true" /> : <Circle aria-hidden="true" />}{typeof text === 'string' ? text : state}
  </Badge>;
}
export function StorageCard({ data, vaultId, t, busy, onVault }: { data: Snapshot; vaultId: string; t: Dictionary; busy: boolean; onVault: (id: string) => void }) {
  const vault = data.vaults.find((v) => v.id === vaultId);
  const volume = mountedVolume(data, vault);
  if (!vault) return null;
  return <section className="card disk-card" aria-label={t.chooseVault}><XrayDisk on={!!volume} /><div className="disk-content"><h2>{volume ? t.driveReady : t.driveUnavailable}</h2>
    <p className="path muted" title={vault.path}>{volume ? `${diskName(volume.drive)} · ${vault.path.split('/').pop()}` : t.easy.plugDisk.replace('{disk}', diskName(vault.drive))}</p>
    <VaultSelect data={data} value={vaultId} busy={busy} t={t} onChange={onVault} />
    {volume && <Space volume={volume} language={data.preferences.language} t={t} />}<SignatureBadge state={volume && data.signatures?.[vault.id]} t={t} /></div></section>;
}
/** Used space as a bar and as words; the bar turns amber above 90 %. */
function Space({ volume, language, t }: { volume: Snapshot['volumes'][number]; language: string; t: Dictionary }) {
  const { total_bytes: total, free_bytes: free } = volume;
  const usage = total && free !== null ? Math.max(0, Math.min(100, (1 - free / total) * 100)) : null, low = usage !== null && usage > 90;
  return <>{usage !== null && <progress aria-label={t.used} max="100" value={usage} data-low={low} />}<p className="small muted">{size(free, language)} {t.free} · {size(total, language)} {t.volumeCapacity}{low && <><br />{t.ui.lowSpace}</>}</p></>;
}
export function ProjectList({ data, vaultId, query, t, busy, onOpen, onScan, onSync, onSave }: { data: Snapshot; vaultId: string; query: string; t: Dictionary; busy: boolean; onOpen: (p: Project) => void; onScan: (p: Project) => void; onSync: (p: Project) => void; onSave: (p: Project) => void }) {
  const projects = data.projects.filter((p) => !p.archived && `${p.name} ${p.path}`.toLocaleLowerCase().includes(query.toLocaleLowerCase()));
  return <div className="project-list">{projects.length === 0 && <p className="empty-inline">{t.noMatches}</p>}{projects.slice(0, 100).map((p) => {
    const state = projectState(p, data, vaultId), last = data.versions.find((v) => v.project_id === p.id && (!vaultId || v.vault_id === vaultId)), scanned = data.scans[p.id];
    const vault = data.vaults.find((v) => v.id === vaultId), ready = !!mountedVolume(data, vault), todo = state === 'unbacked' || state === 'dirty';
    return <article className="project-row" key={p.id}><div className="project-icon"><FolderGit2 aria-hidden="true" /></div><div className="project-main"><Button variant="ghost" className="project-name" onClick={() => onOpen(p)} disabled={busy}>{p.name}<ChevronRight aria-hidden="true" /></Button><p className="path muted small" title={p.path}>{shortPath(p.path)}</p><div className="row wrap small muted">{p.mode !== 'git' && <Badge>{modeLabel(t,p.mode)}</Badge>}<span>{last ? `${t.ui.lastBackup} ${date(last.created_at_ms, data.preferences.language)}` : t.noVersions}{scanned && ` · ${t.lastScan} ${date(scanned.scanned_at_ms, data.preferences.language)}`}</span></div></div><div className="project-actions"><StateBadge state={state} mode={p.mode} t={t} /><div className="row"><Button size="sm" variant="outline" onClick={() => onScan(p)} disabled={busy}>{t.scan}</Button>{p.mode === 'git' && state === 'dirty' ? <Button size="sm" variant="tonal" onClick={() => onSave(p)} disabled={busy}>{t.easy.save}</Button> : <Button size="sm" variant={todo ? 'tonal' : 'outline'} onClick={() => onSync(p)} disabled={busy || !ready} title={ready ? undefined : t.ui.status.unplugged}>{p.mode === 'git' ? t.sync : t.smart.sync}</Button>}</div></div></article>;
  })}{projects.length > 100 && <p className="muted">{t.limitList}</p>}</div>;
}
export function VersionList({ versions, data, t, busy, onRestore, onVerify, named = true }: { versions: Version[]; data: Snapshot; t: Dictionary; busy: boolean; named?: boolean; onRestore: (v: Version) => void; onVerify?: (v: Version) => void }) {
  return <div className="version-list">{!versions.length && <p className="empty-inline">{t.noVersions}</p>}{versions.slice(0, 100).map((v) => {
    const when = date(v.created_at_ms, data.preferences.language), vault = data.vaults.find((x) => x.id === v.vault_id);
    return <article className="version-row" key={v.id}><History aria-hidden="true" /><div className="grow"><div className="row wrap"><strong>{named ? data.projects.find((p) => p.id === v.project_id)?.name ?? v.project_id : when}</strong><StateBadge state={v.state} mode={v.mode} t={t} /></div>{v.message && <p className="path">{v.message}</p>}
      <p className="small muted">{[named && when, vault && `${diskName(vault.drive)} · ${vault.path.split('/').pop()}`, (v.mode ?? 'git') !== 'git' && modeLabel(t, v.mode ?? 'git')].filter(Boolean).join(' · ')}</p>
      <details className="small"><summary>{t.ui.details}</summary><div>{v.git_commit_id && <code className="commit">{t.commit}: {v.git_commit_id}</code>}{v.kopia_snapshot_id && <code className="commit">{t.smart.snapshotId}: {v.kopia_snapshot_id}</code>}</div></details></div>
      <div className="row wrap">{onVerify && <Button variant="ghost" size="sm" disabled={busy || v.state !== 'verified'} onClick={() => onVerify(v)}>{t.smart.verify}</Button>}<Button variant="outline" size="sm" disabled={busy || v.state !== 'verified'} onClick={() => onRestore(v)}>{t.restore}</Button></div></article>;
  })}{versions.length > 100 && <p>{t.limitList}</p>}</div>;
}
/** Colours a comparison; the + and - signs stay, so colour is never the only clue. */
export function Diff({ text }: { text: string }) {
  const lines = useMemo(() => /^(diff --git|@@ )/m.test(text) ? text.split('\n') : [], [text]);
  if (!lines.length || lines.length > 4000) return <pre className="diff" tabIndex={0}>{text}</pre>;
  const kind = (line: string) => /^(diff |index |\+\+\+|---|@@)/.test(line) ? 'meta' : line.startsWith('+') ? 'added' : line.startsWith('-') ? 'removed' : undefined;
  return <pre className="diff" tabIndex={0}>{lines.map((line, index) => <span key={index} data-line={kind(line)}>{line}</span>)}</pre>;
}
export function modeLabel(t: Dictionary, mode: Project['mode']) { return mode === 'git' ? t.smart.modeGit : mode === 'snapshot' ? t.smart.modeSnapshot : t.smart.modeHybrid; }
export function Changes({ changes, title, total = changes.length, t, busy, onDiff }: { changes: Change[]; title: string; total?: number; t: Dictionary; busy: boolean; onDiff?: (path: string) => void }) {
  return <section className="change-group"><h3>{title} ({total})</h3>{!changes.length && <p className="muted">{total ? t.limitBackend : t.noChanges}</p>}{changes.slice(0, 100).map((change) => { const body = <><FileText aria-hidden="true" /><span className="path grow">{change.path}</span><Badge tone={change.kind === 'deleted' ? 'danger' : 'warning'}>{t[change.kind as 'added' | 'modified' | 'deleted'] ?? t.modified}</Badge></>; return onDiff ? <button className="file-row" key={change.path} disabled={busy} onClick={() => onDiff(change.path)}>{body}</button> : <div className="file-row" key={change.path}>{body}</div>; })}{changes.length > 100 && <p>{t.limitList}</p>}{total > changes.length && <p className="muted small">{t.limitBackend}</p>}</section>;
}
export function DetailPanel({ detail, data, tab, setTab, diff, t, busy, onDiff, onRestore, onRename, onArchive, onPolicy, onVerify, onFile, onCommit, shownCommit = '' }: { detail: Detail; onFile?: (path: string) => void; onCommit?: (id: string) => void; shownCommit?: string; data: Snapshot; tab: string; setTab: (v: string) => void; diff: string | null; t: Dictionary; busy: boolean; onDiff: (path: string) => void; onRestore: (v: Version) => void; onRename: () => void; onArchive: () => void; onPolicy?: () => void; onVerify?: (v: Version) => void }) {
  const tabs = [['changes', t.changes], ['versions', t.versions], ['files', t.files], ...(detail.commits ? [['commits', t.easy.history]] : []), ['settings', t.projectSettings]];
  return <section className="card">
    <div className="tabs" role="tablist" aria-label={t.nav.detail} onKeyDown={(event) => {
      const index = Math.max(0, tabs.findIndex(([id]) => id === tab));
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : event.key === 'ArrowRight' ? (index + 1) % tabs.length : event.key === 'ArrowLeft' ? (index + tabs.length - 1) % tabs.length : -1;
      if (next >= 0) { event.preventDefault(); setTab(tabs[next][0]); event.currentTarget.querySelectorAll<HTMLButtonElement>('[role=tab]')[next]?.focus(); }
    }}>{tabs.map(([id, label]) => <button key={id} role="tab" tabIndex={tab === id ? 0 : -1} aria-selected={tab === id} aria-controls={`panel-${id}`} id={`tab-${id}`} onClick={() => setTab(id)}>{label}</button>)}</div>
    <div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`}>
      {detail.error && <p className="notice" role="status">{errorText(t, detail.error.code)}</p>}
      {tab === 'changes' && !detail.project.archived && <>{detail.comparison_error ? <p className="notice error" role="alert">{t.comparisonUnavailable} · {detail.comparison_error.code}</p> : <Changes changes={detail.pending} total={detail.pending_total} title={detail.project.mode === 'git' ? t.committedChanges : t.smart.changes} t={t} busy={busy} onDiff={detail.project.mode === 'snapshot' ? undefined : onDiff} />}{detail.project.mode === 'git' && <Changes changes={detail.scan?.changes ?? []} total={detail.working_total} title={t.workingChanges} t={t} busy={busy} onDiff={onDiff} />}{detail.project.mode === 'snapshot' ? <p className="muted">{t.smart.preview}</p> : <><h3>{t.textDiff}</h3>{diff === null ? <p className="muted">{t.selectFile}</p> : <Diff text={diff} />}</>}</>}
      {tab === 'versions' && <VersionList named={false} versions={detail.versions} data={data} t={t} busy={busy} onRestore={onRestore} onVerify={onVerify} />}
      {tab === 'files' && !detail.project.archived && <>
        {detail.files.slice(0, 100).map((path) => detail.project.mode === 'snapshot'
          ? <div className="file-row" key={path}><FileText aria-hidden="true" /><span className="path">{path}</span></div>
          : <button className="file-row" key={path} onClick={() => (onFile ?? onDiff)(path)} disabled={busy}><FileText aria-hidden="true" /><span className="path">{path}</span></button>)}
        {detail.files.length > 100 && <p>{t.limitList}</p>}
        {(detail.files_total ?? detail.files.length) > detail.files.length && <p>{t.limitBackend}</p>}
        {detail.project.mode === 'snapshot' ? <p className="muted">{t.smart.preview}</p> : <><h3>{diff === null && detail.readme ? t.easy.readme : t.easy.content}</h3><pre className="diff" tabIndex={0}>{diff ?? detail.readme ?? t.selectFile}</pre></>}
      </>}
      {tab === 'commits' && detail.commits && <><p className="muted">{t.easy.historyHelp}</p><Commits commits={detail.commits} saved={detail.versions.filter((v) => v.state === 'verified').map((v) => v.git_commit_id)} shown={shownCommit} language={data.preferences.language} busy={busy} t={t} onShow={(id) => onCommit?.(id)} />{shownCommit && diff !== null && <><h3>{t.easy.commitContent}</h3><Diff text={diff} /></>}</>}
      {tab === 'settings' && <div className="stack"><p className="small muted">{t.mode} : {modeLabel(t, detail.project.mode)}</p><Button variant="outline" onClick={onRename} disabled={busy}>{t.rename}</Button>{detail.project.mode !== 'git' && <><p>{t.smart.exclusionHelp}</p><pre className="diff">{detail.project.exclusions?.join('\n') ?? ''}</pre>{onPolicy && <Button variant="outline" onClick={onPolicy} disabled={busy}>{t.smart.policy}</Button>}</>}<p className="muted">{t.archiveHelp}</p><Button variant="destructive" disabled={busy || detail.project.archived} onClick={onArchive}><Archive aria-hidden="true" />{t.archive}</Button></div>}
    </div></section>;
}
export function StoragePanel({ data, t, busy, onInitialize, onSetup, onStats, onSign, stats }: { data: Snapshot; t: Dictionary; busy: boolean; onInitialize: (mount: string) => void; onSetup?: (vault: Vault) => void; onStats?: (vault: Vault) => void; onSign?: (vault: Vault) => void; stats?: Record<string, number> }) {
  const used = (id: string) => data.vaults.some((vault) => vault.drive.volume_id === id), language = data.preferences.language;
  const external = data.volumes.filter((volume) => volume.drive.external);
  return <><div className="volume-grid">{!external.length && <section className="card empty-state"><HardDrive aria-hidden="true" /><h2>{t.noDrive}</h2><p className="muted">{t.easy.step1Help}</p></section>}{external.map((volume) => { const { drive } = volume, known = used(drive.volume_id); return <section className="card disk-card" key={drive.mount_root}><XrayDisk /><div className="disk-content stack"><div className="row wrap"><h2 className="path">{diskName(drive)}</h2>{known && <Badge tone="success"><CheckCircle2 aria-hidden="true" />{t.ui.inUse}</Badge>}{drive.read_only && <Badge tone="warning">{t.readOnly}</Badge>}</div>
    <div><Space volume={volume} language={language} t={t} /></div>
    {drive.read_only && <p className="small">{t.easy.diskReadOnly}</p>}
    {!drive.read_only && careful(drive.filesystem) && <p className="small">{t.easy.diskFormat.replace('{format}', formatName(drive.filesystem))}</p>}
    {!drive.read_only && !plugged(drive.mount_root) && <p className="small">{t.easy.diskSecond}</p>}
    {!drive.read_only && <Button variant={known ? 'outline' : undefined} disabled={busy} onClick={() => onInitialize(drive.mount_root)}><Plus aria-hidden="true" />{known ? t.easy.anotherSpace : t.initialize}</Button>}
    <details className="small muted"><summary>{t.ui.details}</summary><p>{drive.filesystem} · {drive.mount_root}</p><p>{t.identity}: <code>{drive.volume_id}</code></p></details></div></section>; })}</div>
    <h2 className="section-title">{t.vault}</h2>{data.vaults.map((vault) => { const on = !!mountedVolume(data, vault), signature = data.signatures?.[vault.id]; return <section className="card stack vault-list" key={vault.id}><div><h3 className="path">{vault.path.split('/').pop()}</h3><p className="path small muted">{vault.path}</p></div><div className="row wrap"><Badge tone={on ? 'success' : 'muted'}>{on ? <CheckCircle2 aria-hidden="true" /> : <Circle aria-hidden="true" />}{on ? t.driveReady : t.driveUnavailable}</Badge><SignatureBadge state={signature} t={t} /></div>
      {onSign && signature && signature !== 'valid' && <Button disabled={busy} onClick={() => onSign(vault)}><ShieldCheck aria-hidden="true" />{t.easy.sign}</Button>}
      <details><summary>{t.ui.advanced}</summary><div className="row wrap">{onSetup && <Button variant="outline" size="sm" disabled={busy || !on} onClick={() => onSetup(vault)}>{t.smart.setup}</Button>}{onStats && <Button variant="outline" size="sm" disabled={busy || !on} onClick={() => onStats(vault)}>{t.smart.stats}</Button>}</div>{stats?.[vault.id] !== undefined && <p>{t.smart.physical}: {size(stats[vault.id], language)}</p>}</details></section>; })}{!data.vaults.length && <p className="muted">{t.noVault}</p>}</>;
}
export function SettingsPanel({ prefs, system, version, t, busy, onChange, onAgents }: { onAgents: () => void; prefs: Preferences; system: { language: Language; theme: Theme }; version: string; t: Dictionary; busy: boolean; onChange: (v: Preferences) => void }) {
  const names = { fr: 'Français', en: 'English' }, modes = { dark: t.dark, light: t.light };
  return <div className="settings-grid">
    <section className="card stack"><h2>{t.preferences}</h2>
      <label>{t.language}<select aria-label={t.language} value={prefs.language} disabled={busy} onChange={(e) => onChange({ ...prefs, language: e.target.value as Preferences['language'] })}><option value="auto">{t.ui.sameAsPc} ({names[system.language]})</option><option value="fr">{names.fr}</option><option value="en">{names.en}</option></select></label>
      <label>{t.theme}<select aria-label={t.theme} value={prefs.theme} disabled={busy} onChange={(e) => onChange({ ...prefs, theme: e.target.value as Preferences['theme'] })}><option value="auto">{t.ui.sameAsPc} ({modes[system.theme]})</option><option value="dark">{t.dark}</option><option value="light">{t.light}</option></select></label>
      <label className="checkbox"><input type="checkbox" checked={prefs.compact} disabled={busy} onChange={(e) => onChange({ ...prefs, compact: e.target.checked })} />{t.compact}</label></section>
    <section className="card stack"><h2>{t.ui.safety}</h2><p>{t.manualOnly}</p><p>{t.securityHelp}</p></section>
    <section className="card stack"><h2>{t.ui.advanced}</h2><p className="muted">{t.ui.agentsHelp}</p><Button variant="outline" onClick={onAgents}>{t.nav.mcp}</Button></section>
    <section className="card stack about"><div className="row"><Mark /><div><h2>{t.ui.about}</h2><p className="small muted">WeKa v{version}</p></div></div><p className="small muted">{t.smartLabels.about}</p><details><summary>{t.licenses}</summary><pre className="diff">{notices}</pre></details></section>
  </div>;
}
export function SearchField({ value, onChange, label }: { value: string; onChange: (v: string) => void; label: string }) { return <label className="search"><Search aria-hidden="true" /><span className="sr-only">{label}</span><input value={value} onChange={(e) => onChange(e.target.value)} placeholder={label} /></label>; }
