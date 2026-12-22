import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { backend } from '../services/backend';
import type { ClientEntry } from '../../types/backend';

class ClientsStore {
	entries = $state<ClientEntry[]>([]);

	async load() {
		this.entries = await backend.clientsGet();
	}

	apply(entries: ClientEntry[]) {
		this.entries = entries;
	}

	get hasClients(): boolean {
		return this.entries.length > 0;
	}

	get selectedPids(): number[] {
		return this.entries.filter((entry) => entry.selected).map((entry) => entry.pid);
	}

	selected(pid: number): boolean {
		return this.entries.some((entry) => entry.pid === pid && entry.selected);
	}

	async setSelected(pid: number, selected: boolean) {
		await backend.setClient(pid, selected);
	}

	async listenForChanges(): Promise<UnlistenFn> {
		return listen<ClientEntry[]>('clients-changed', (event) => {
			this.entries = event.payload;
		});
	}
}

export const clients = new ClientsStore();
