import { invoke } from '@tauri-apps/api/core';

// One shared copy of the settings for the Capture and Settings pages.
export const settings = $state({ value: null, error: '' });

export async function loadSettings() {
  settings.value = await invoke('get_settings');
}

export async function saveSettings(change) {
  const next = { ...settings.value, ...change };
  try {
    await invoke('set_settings', { settings: next });
    settings.value = next;
    settings.error = '';
    document.documentElement.dataset.theme = next.theme ?? 'midnight';
    return true;
  } catch (e) {
    settings.error = String(e);
    return false;
  }
}

// Game folder name to its icon file (see game_icons in main.rs).
export const icons = $state({ map: {} });

export async function loadIcons() {
  icons.map = await invoke('game_icons');
}
