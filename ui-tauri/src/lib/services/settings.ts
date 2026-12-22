import { invoke } from '@tauri-apps/api/core';
import type { Settings } from '../../types/settings';

export const settingsService = {
	get: () => invoke<Settings>('settings_get'),
	update: (settings: Settings) => invoke<Settings>('settings_update', { settings }),
	save: () => invoke<void>('settings_save'),
	reset: () => invoke<void>('settings_reset'),
	theme: () => invoke<Record<string, unknown>>('theme_get'),
	editorHtml: () => invoke<string | null>('theme_editor_html'),
	themeDir: () => invoke<string>('theme_dir')
};
