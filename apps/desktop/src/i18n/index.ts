import fr from './fr.json';
import en from './en.json';
export const dictionaries = { fr, en };
export type Dictionary = typeof fr;
export function errorText(t: Dictionary, code: string) { return code.endsWith('_limit') ? t.resourceLimit : t.smartErrors[code as keyof typeof t.smartErrors] ?? t.errors[code as keyof typeof t.errors] ?? t.errors.internal; }
