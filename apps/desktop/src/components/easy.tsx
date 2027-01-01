import { CheckCircle2, Circle, FolderOpen, HardDrive, Plus, ShieldCheck, AlertTriangle } from 'lucide-react';
import type { Commit, Drive, LeftOut, SignatureState, Snapshot, Vault } from '../lib/types';
import type { Dictionary } from '../i18n';
import { Button } from './ui/button';
import { Badge } from './panels';
import { date, size } from '../lib/utils';

export const DEFAULT_VAULT = 'WeKa-sauvegardes';
export const mountedVolume = (data: Snapshot, vault?: Vault) => vault && data.volumes.find((v) => v.drive.volume_id === vault.drive.volume_id && v.drive.mount_root === vault.drive.mount_root);
export const diskName = (drive: Drive) => drive.mount_root.split('/').filter(Boolean).pop() ?? drive.mount_root;
/** Changes only when a disk appears, disappears or moves; free space is ignored. */
export const diskKey = (volumes: Snapshot['volumes']) => volumes.map((v) => `${v.drive.volume_id}|${v.drive.mount_root}|${v.drive.device_id}|${v.drive.read_only}`).sort().join('\n');

/** X-ray view of a disk: clear shell, stacked platters, and a core lit only when plugged in. */
export function XrayDisk({ on = true }: { on?: boolean }) {
  return <svg className="xray-disk" viewBox="0 0 80 80" aria-hidden="true" opacity={on ? 1 : .55}>
    <ellipse cx="40" cy="70" rx="27" ry="4" fill="#000" opacity=".28" />
    <g fill="currentColor" stroke="currentColor"><path d="M12 24v32c0 7 12 12 28 12s28-5 28-12V24" fillOpacity=".08" strokeWidth="1.800" />{[52, 42, 32].map((y) => <ellipse key={y} cx="40" cy={y} rx="22" ry="7.500" fillOpacity=".12" strokeOpacity=".5" strokeWidth="1.200" />)}<ellipse cx="40" cy="24" rx="28" ry="11" fillOpacity=".16" strokeWidth="1.800" /><ellipse cx="40" cy="24" rx="24" ry="8.700" fill="none" strokeOpacity=".4" /></g>
    <path d="M40 24v28" stroke={on ? 'var(--success)' : 'currentColor'} strokeWidth="3" strokeLinecap="round" opacity=".7" /><ellipse cx="40" cy="24" rx="7" ry="3" fill={on ? 'var(--success)' : 'currentColor'} />
    <path d="M16 31c1 12 1 20 0 26" fill="none" stroke="var(--titanium-light)" strokeWidth="1.800" strokeLinecap="round" opacity=".55" />
  </svg>;
}
/** One sentence that answers "are my projects safe?", with the one useful action. */
export function StatusCard({ counts, vault, mounted, t, children }: { counts: { total: number; todo: number; unknown: number; safe: number }; vault: boolean; mounted: boolean; t: Dictionary; children: React.ReactNode }) {
  const s = t.ui.status, some = (n: number, one: string, many: string) => n === 1 ? one : many.replace('{n}', String(n));
  const [tone, title] = !vault ? ['warning', s.noDisk] : !mounted ? ['warning', s.unplugged] : counts.todo ? ['warning', some(counts.todo, s.todoOne, s.todo)] : counts.unknown ? ['muted', some(counts.unknown, s.checkOne, s.check)] : ['success', s.safe];
  return <section className="card status-card" data-tone={tone}><div className="row"><span className="status-icon">{tone === 'success' ? <CheckCircle2 aria-hidden="true" /> : tone === 'muted' ? <Circle aria-hidden="true" /> : <AlertTriangle aria-hidden="true" />}</span><div><h2>{title}</h2><p className="small muted">{s.asOf}</p></div></div>
    <dl className="counts">{[[t.pendingCount, counts.todo], [t.unknownCount, counts.unknown], [t.verifiedCount, counts.safe]].map(([label, count]) => <div key={label}><dt>{label}</dt><dd>{count}</dd></div>)}</dl>
    <div className="row wrap">{children}</div></section>;
}
export function VaultSelect({ data, value, busy, t, onChange }: { data: Snapshot; value: string; busy: boolean; t: Dictionary; onChange: (id: string) => void }) {
  if (data.vaults.length < 2) return null;
  return <label className="vault-select"><span className="sr-only">{t.chooseVault}</span><select value={value} disabled={busy} onChange={(event) => onChange(event.target.value)}>{data.vaults.map((v) => <option key={v.id} value={v.id}>{diskName(v.drive)} · {v.path.split('/').pop()}{mountedVolume(data, v) ? '' : ` (${t.easy.unplugged})`}</option>)}</select></label>;
}
export function SignatureBadge({ state, t }: { state?: SignatureState; t: Dictionary }) {
  if (!state) return null;
  const good = state === 'valid';
  return <Badge tone={good ? 'success' : 'warning'}>{good ? <ShieldCheck aria-hidden="true" /> : <AlertTriangle aria-hidden="true" />}{t.easy.signature[state]}</Badge>;
}
/** The whole of WeKa in three steps; hidden once each one has been done. */
export function Steps({ data, vaultId, busy, t, onStorage, onAdd }: { data: Snapshot; vaultId: string; busy: boolean; t: Dictionary; onStorage: () => void; onAdd: () => void }) {
  const steps = [
    { done: data.vaults.length > 0, title: t.easy.step1, help: t.easy.step1Help, action: <Button size="sm" disabled={busy} onClick={onStorage}><HardDrive aria-hidden="true" />{t.easy.seeDisks}</Button> },
    { done: data.projects.some((p) => !p.archived), title: t.easy.step2, help: t.easy.step2Help, action: <Button size="sm" disabled={busy} onClick={onAdd}><FolderOpen aria-hidden="true" />{t.easy.chooseProject}</Button> },
    { done: data.versions.some((v) => v.state === 'verified' && (!vaultId || v.vault_id === vaultId)), title: t.easy.step3, help: t.easy.step3Help, action: null },
  ];
  if (steps.every((step) => step.done)) return null;
  const next = steps.findIndex((step) => !step.done);
  return <section className="card" aria-label={t.easy.stepsTitle}><h2>{t.easy.stepsTitle}</h2><ol className="steps">{steps.map((step, index) => <li key={step.title} data-done={step.done} aria-current={index === next ? 'step' : undefined}>{step.done ? <CheckCircle2 aria-hidden="true" /> : <Circle aria-hidden="true" />}<div className="grow"><strong>{index + 1}. {step.title}</strong>{step.done && <span className="sr-only"> — {t.easy.done}</span>}<p className="small muted">{step.help}</p></div>{index === next && step.action}</li>)}</ol></section>;
}
/** The name people read on the box. */
export const formatName = (filesystem: string) => ({ exfat: 'exFAT', vfat: 'FAT32' })[filesystem] ?? filesystem;
/** Formats without a journal: accepted, but a sudden removal can damage them. */
export const careful = (filesystem: string) => ['exfat', 'vfat'].includes(filesystem);
/** Mounted for the person at the screen, unlike a second disk fixed in the computer. */
export const plugged = (mount: string) => /^(\/run)?\/media\//.test(mount);
/** Plugged disks that WeKa does not know yet. Fixed ones wait in the Disks page. */
export function NewDisks({ data, busy, t, onUse }: { data: Snapshot; busy: boolean; t: Dictionary; onUse: (mount: string) => void }) {
  const unknown = data.volumes.filter(({ drive }) => drive.external && plugged(drive.mount_root) && !data.vaults.some((v) => v.drive.volume_id === drive.volume_id));
  return <>{unknown.map(({ drive }) => {
    const usable = !drive.read_only;
    return <section className="card disk-card" key={drive.mount_root}><XrayDisk on={usable} /><div className="disk-content"><h2>{t.easy.newDisk} : {diskName(drive)}</h2><p>{usable ? t.easy.newDiskHelp : t.easy.diskReadOnly}</p>{usable && careful(drive.filesystem) && <p className="small muted">{t.easy.diskFormat.replace('{format}', formatName(drive.filesystem))}</p>}{usable && <Button disabled={busy} onClick={() => onUse(drive.mount_root)}><Plus aria-hidden="true" />{t.easy.useDisk}</Button>}</div></section>;
  })}</>;
}
export function Commits({ commits, saved, shown, language, busy, t, onShow }: { commits: Commit[]; saved: string[]; shown: string; language: string; busy: boolean; t: Dictionary; onShow: (id: string) => void }) {
  return <ol className="commits">{commits.map((commit) => <li key={commit.id}><button className="file-row" disabled={busy} aria-pressed={shown === commit.id} onClick={() => onShow(commit.id)}><span className="grow"><strong className="path">{commit.message}</strong><span className="small muted commit-meta">{date(commit.created_at_ms, language as 'fr' | 'en')} · {commit.author} · <code>{commit.id.slice(0, 7)}</code></span></span>{saved.includes(commit.id) && <Badge tone="success"><CheckCircle2 aria-hidden="true" />{t.easy.onDisk}</Badge>}</button></li>)}</ol>;
}
/** Files the project's own .gitignore keeps out of a Git version: never silent. */
export function LeftOutNotice({ t, language, value }: { t: Dictionary; language: string; value?: LeftOut | null }) {
  if (!value?.total) return null;
  return <div className="notice warning"><AlertTriangle aria-hidden="true" /><div><strong>{t.easy.leftOut.replace('{count}', String(value.total)).replace('{size}', size(value.bytes, language))}</strong><p className="path">{value.paths.slice(0, 20).join(', ')}{value.total > 20 && ' …'}</p><p className="small">{t.easy.leftOutHelp}</p></div></div>;
}
