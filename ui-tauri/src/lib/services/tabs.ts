import { invoke } from '@tauri-apps/api/core';
import type { TabData } from '../../types/backend';

export const tabsService = {
	list: () => invoke<TabData[]>('tabs_list'),
	save: (tab: TabData) => invoke<void>('tabs_save', { tab }),
	delete: (name: string) => invoke<void>('tabs_delete', { name }),
	rename: (oldName: string, newName: string) =>
		invoke<void>('tabs_rename', { oldName, newName }),
	clear: () => invoke<void>('tabs_clear'),
	folder: () => invoke<string>('tabs_folder')
};
