import type { TabData } from '../../types/backend';

export interface EditorTab {
	id: number;
	name: string;
	content: string;
}

class EditorTabsStore {
	tabs = $state<EditorTab[]>([]);
	selectedId = $state(0);
	private nextId = 1;

	init(saved: TabData[]) {
		this.tabs = [];
		this.nextId = 1;
		this.selectedId = 0;
		if (saved.length === 0) {
			this.add('Script 1');
			return;
		}
		for (const tab of saved) {
			this.tabs.push({ id: this.nextId++, name: tab.name, content: tab.content });
		}
		this.selectedId = this.tabs[0].id;
	}

	add(name?: string, content = ''): EditorTab {
		const base = name ?? `Script ${this.tabs.length + 1}`;
		let candidate = base;
		let count = 1;
		while (this.tabs.some((tab) => tab.name === candidate)) {
			candidate = `${base} (${count})`;
			count += 1;
		}
		const tab: EditorTab = { id: this.nextId++, name: candidate, content };
		this.tabs.push(tab);
		this.selectedId = tab.id;
		return tab;
	}

	remove(id: number) {
		const index = this.tabs.findIndex((tab) => tab.id === id);
		if (index < 0) return;
		this.tabs.splice(index, 1);
		if (this.selectedId === id) {
			const next = this.tabs[Math.max(0, index - 1)] ?? this.tabs[0];
			this.selectedId = next?.id ?? 0;
		}
	}

	rename(id: number, name: string) {
		const tab = this.tabs.find((tab) => tab.id === id);
		if (tab) tab.name = name;
	}

	select(id: number) {
		this.selectedId = id;
	}

	find(id: number): EditorTab | undefined {
		return this.tabs.find((tab) => tab.id === id);
	}

	get selected(): EditorTab | undefined {
		return this.find(this.selectedId);
	}
}

export const editorTabs = new EditorTabsStore();
