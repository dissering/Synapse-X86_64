import { getCurrentWindow } from '@tauri-apps/api/window';
import { randomTitle } from './format';

/** Every WinForms form assigns itself a random 12-letter caption. */
export function applyRandomWindowTitle() {
	void getCurrentWindow().setTitle(randomTitle(12));
}
