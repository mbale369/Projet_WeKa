import { clsx, type ClassValue } from 'clsx';
export function cn(...values: ClassValue[]) { return clsx(values); }
export function date(value: number, lang: string) { return new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(value); }
export function time(value: number, lang: string) { return new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(value); }
/** Shorter for people; the full path stays available as a tooltip. */
export function shortPath(path: string) { return path.replace(/^\/home\/[^/]+(?=\/|$)/, '~'); }
export function size(value: number | null, lang: string) {
  if (value === null) return '—';
  const index = value < 1024 ? 0 : Math.min(3, Math.floor(Math.log(value) / Math.log(1024)));
  return `${new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(value / 1024 ** index)} ${['B', 'KiB', 'MiB', 'GiB'][index]}`;
}
