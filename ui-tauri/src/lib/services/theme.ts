import { invoke } from '@tauri-apps/api/core';
import { open as openDialog } from '@tauri-apps/plugin-dialog';

export const themeMediaService = {
	/** Validates and copies a file into the managed media folder; returns its stored path. */
	import: (path: string) => invoke<string>('theme_media_import', { path }),
	/** Raw bytes of a stored background, bounded by the backend size cap. */
	load: (path: string) => invoke<ArrayBuffer>('theme_media_load', { path })
};

const MEDIA_FILTERS = [
	{ name: 'Images (*.png, *.jpg, *.webp)', extensions: ['png', 'jpg', 'jpeg', 'webp'] },
	{ name: 'Videos (*.mp4, *.webm)', extensions: ['mp4', 'webm'] }
];

/** Opens the Tauri file dialog and imports the chosen image or video. */
export async function pickBackgroundMedia(): Promise<string | null> {
	const path = await openDialog({
		multiple: false,
		title: 'Choose Background',
		filters: MEDIA_FILTERS
	});
	if (typeof path !== 'string') return null;
	return themeMediaService.import(path);
}
