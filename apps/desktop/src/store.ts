import { create } from 'zustand';
import type { ApiError, Detail, Route, Snapshot } from './lib/types';
interface State { snapshot: Snapshot | null; route: Route; selected: string; query: string; vaultId: string; detail: Detail | null; busy: string | null; error: ApiError | null; notice: string; set: (patch: Partial<Omit<State, 'set'>>) => void }
export const useDesktop = create<State>((set) => ({ snapshot: null, route: 'overview', selected: '', query: '', vaultId: '', detail: null, busy: null, error: null, notice: '', set }));
