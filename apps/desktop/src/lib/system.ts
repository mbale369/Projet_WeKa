import { useEffect, useState } from 'react';
import type { Language, Preferences, Theme } from './types';

const darkQuery = () => typeof window.matchMedia === 'function' ? window.matchMedia('(prefers-color-scheme: dark)') : null;
/** Follows the computer's dark or light mode, also when it changes while WeKa is open. */
export function useSystemTheme(): Theme {
  const [dark, setDark] = useState(() => darkQuery()?.matches ?? true);
  useEffect(() => {
    const query = darkQuery();
    if (!query) return;
    const update = () => setDark(query.matches);
    update();
    query.addEventListener('change', update);
    return () => query.removeEventListener('change', update);
  }, []);
  return dark ? 'dark' : 'light';
}
/** The session language read by Rust comes first; the web view is only a fallback. */
export const systemLanguage = (native?: Language | null): Language => native ?? (navigator.language.toLowerCase().split('-')[0] === 'fr' ? 'fr' : 'en');
export const chosenLanguage = (prefs: Preferences | undefined, system: Language): Language => !prefs || prefs.language === 'auto' ? system : prefs.language;
export const chosenTheme = (prefs: Preferences | undefined, system: Theme): Theme => !prefs || prefs.theme === 'auto' ? system : prefs.theme;
