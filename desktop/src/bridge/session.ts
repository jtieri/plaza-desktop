import { invoke } from '@tauri-apps/api/core';

// The bearer token stays on the native side. The UI can only ask about it

export function hasSession(): Promise<boolean> {
  return invoke<boolean>('has_session');
}

export function clearSession(): Promise<void> {
  return invoke<void>('clear_session');
}
