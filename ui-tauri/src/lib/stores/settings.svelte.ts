import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { settingsService } from '../services/settings';
import { DEFAULT_SETTINGS, type Settings } from '../../types/settings';

class SettingsStore {
	value = $state<Settings>({ ...DEFAULT_SETTINGS });
	loaded = $state(false);

	async load() {
		this.value = await settingsService.get();
		this.loaded = true;
	}

	apply(settings: Settings) {
		this.value = settings;
	}

	async update(patch: Partial<Settings>) {
		const next = { ...this.value, ...patch };
		this.value = await settingsService.update(next);
		await settingsService.save();
	}

	async save() {
		await settingsService.save();
	}

	async listenForChanges(): Promise<UnlistenFn> {
		return listen<Settings>('settings-changed', (event) => {
			this.value = event.payload;
		});
	}
}

export const settings = new SettingsStore();
