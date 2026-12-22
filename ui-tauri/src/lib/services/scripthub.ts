import { invoke } from '@tauri-apps/api/core';
import type { ScriptbloxPage, ScriptbloxScript } from '../../types/scriptblox';

export const scriptbloxService = {
	browse: (page: number) => invoke<ScriptbloxPage>('scriptblox_browse', { page }),
	search: (query: string, page: number) =>
		invoke<ScriptbloxPage>('scriptblox_search', { query, page }),
	get: (id: string) => invoke<ScriptbloxScript>('scriptblox_get', { id }),
	raw: (id: string) => invoke<string>('scriptblox_raw', { id }),
	image: (url: string) => invoke<string>('fetch_image', { url }),
	headshot: (userId: number) => invoke<string>('fetch_player_headshot', { userId })
};
