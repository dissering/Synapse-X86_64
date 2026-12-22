import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { ConsoleEntry } from '../../types/backend';

const MAX_CHARACTERS = 400000;

class ConsoleStore {
	entries = $state<ConsoleEntry[]>([]);
	revision = $state(0);
	private characters = 0;

	append(entry: ConsoleEntry) {
		this.entries.push(entry);
		this.characters += entry.text.length + entry.source.length + 8;
		while (this.characters > MAX_CHARACTERS && this.entries.length > 1) {
			const removed = this.entries.shift();
			if (!removed) break;
			this.characters -= removed.text.length + removed.source.length + 8;
		}
		this.revision += 1;
	}

	clear() {
		this.entries = [];
		this.characters = 0;
		this.revision += 1;
	}

	async listenForEntries(): Promise<UnlistenFn[]> {
		const entry = await listen<ConsoleEntry>('console-entry', (event) => {
			this.append(event.payload);
		});
		const clear = await listen('console-clear', () => {
			this.clear();
		});
		return [entry, clear];
	}
}

export const consoleLog = new ConsoleStore();
