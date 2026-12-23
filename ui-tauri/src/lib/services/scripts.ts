import { invoke } from '@tauri-apps/api/core';

export type FolderPaths = {
	autoexec: string;
	workspace: string;
	scripts: string;
};

export const scriptsService = {
	folder: () => invoke<string>('scripts_folder'),
	list: () => invoke<string[]>('scripts_list'),
	read: (name: string) => invoke<string>('scripts_read', { name }),
	create: (name: string) => invoke<void>('scripts_create', { name }),
	rename: (oldName: string, newName: string) =>
		invoke<void>('scripts_rename', { oldName, newName }),
	delete: (name: string) => invoke<void>('scripts_delete', { name }),
	readFile: (path: string) => invoke<string>('file_read', { path }),
	writeFile: (path: string, content: string) => invoke<void>('file_write', { path, content }),
	openFolder: (kind: string) => invoke<void>('open_folder', { kind }),
	openAutoexecFolder: () => invoke<void>('open_autoexec_folder'),
	openWorkspaceFolder: () => invoke<void>('open_workspace_folder'),
	openScriptsFolder: () => invoke<void>('open_scripts_folder'),
	getPaths: () => invoke<FolderPaths>('get_paths')
};
