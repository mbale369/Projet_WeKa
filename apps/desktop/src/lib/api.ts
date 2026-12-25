import { invoke, isTauri } from '@tauri-apps/api/core';
import type { ApiError, Request } from './types';
export async function call<T>(request: Request): Promise<T> {
  if (!isTauri()) throw { code: 'backend_unavailable' } satisfies ApiError;
  return invoke<T>('desktop_call', { request });
}
export function apiError(error: unknown): ApiError {
  if (error && typeof error === 'object' && 'code' in error && typeof error.code === 'string') return error as ApiError;
  return { code: 'internal' };
}
