<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { listen } from '@tauri-apps/api/event';
	import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import Background from '../lib/components/layout/Background.svelte';
	import ResizeBorder from '../lib/components/layout/ResizeBorder.svelte';
	import TabStrip from '../lib/components/layout/TabStrip.svelte';
	import AceEditor from '../lib/components/layout/AceEditor.svelte';
	import type { AceApi } from '../types/editor';
	import WinListBox from '../lib/components/controls/WinListBox.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import ContextMenu from '../lib/components/dialogs/ContextMenu.svelte';
	import UpdatePromptHost from '../lib/components/dialogs/UpdatePromptHost.svelte';
	import { dialogs } from '../lib/stores/dialogs.svelte';
	import { update } from '../lib/stores/update.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { editorTabs } from '../lib/stores/editorTabs.svelte';
	import { clients } from '../lib/stores/clients.svelte';
	import { backend, system } from '../lib/services/backend';
	import { tabsService } from '../lib/services/tabs';
	import { scriptsService } from '../lib/services/scripts';
	import { settingsService } from '../lib/services/settings';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/logo-form.png';

	interface MenuEntry {
		label?: string;
		separator?: boolean;
		disabled?: boolean;
		action?: () => void;
	}
	interface MenuState {
		x: number;
		y: number;
		items: MenuEntry[];
	}

	const OPEN_FILTERS = [
		{ name: 'Text Files (*.txt)', extensions: ['txt'] },
		{ name: 'Lua Files (*.lua)', extensions: ['lua'] },
		{ name: 'Luau Files (*.luau)', extensions: ['luau'] },
		{ name: 'All Files (*.*)', extensions: ['*'] }
	];
	const SAVE_FILTERS = [
		{ name: 'Lua Files (*.lua)', extensions: ['lua'] },
		{ name: 'Text Files (*.txt)', extensions: ['txt'] },
		{ name: 'Luau Files (*.luau)', extensions: ['luau'] },
		{ name: 'All Files (*.*)', extensions: ['*'] }
	];

	let style = $derived(theme.styleString('SynapseX'));
	let viewportWidth = $state(window.innerWidth);
	let titleWidth = $derived(Math.max(0, viewportWidth - 111));
	let scriptItems = $state<string[]>([]);
	let scriptSelected = $state(-1);
	let openedTabs = $state<number[]>([]);
	let menu = $state<MenuState | null>(null);
	let scriptsFolder = $state('');
	let customEditorHtml = $state<string | null>(null);
	let lastConsoleEnabled = settings.value.consoleEnabled;
	const aceApis = new Map<number, AceApi>();

	function message(error: unknown): string {
		return error instanceof Error ? error.message : String(error);
	}

	function tabText(tabId: number): string {
		const tab = editorTabs.find(tabId);
		if (!tab) return '';
		const api = aceApis.get(tabId);
		return api ? api.getText() : tab.content;
	}

	function activeText(): string | null {
		const tab = editorTabs.selected;
		if (!tab) return null;
		return tabText(tab.id);
	}

	$effect(() => {
		const id = editorTabs.selectedId;
		if (id && !openedTabs.includes(id)) openedTabs = [...openedTabs, id];
		if (id) {
			void tick().then(() => aceApis.get(id)?.resize());
		}
	});

	$effect(() => {
		const themeName = settings.value.editorTheme;
		for (const api of aceApis.values()) api.setTheme(themeName);
	});

	$effect(() => {
		const enabled = settings.value.consoleEnabled;
		if (enabled === lastConsoleEnabled) return;
		lastConsoleEnabled = enabled;
		void backend.pushConsoleEnabled(enabled);
	});

	async function refreshScripts(selectName?: string) {
		const names = await scriptsService.list();
		const changed =
			names.length !== scriptItems.length ||
			names.some((name, index) => name !== scriptItems[index]);
		if (!changed && selectName === undefined) return;
		const keep = selectName ?? scriptItems[scriptSelected];
		scriptItems = names;
		const index = keep
			? names.findIndex((name) => name.toLowerCase() === keep.toLowerCase())
			: -1;
		if (index >= 0) scriptSelected = index;
		else if (names.length === 0) scriptSelected = -1;
		else scriptSelected = Math.min(Math.max(scriptSelected, 0), names.length - 1);
	}

	function closeTab(tabId: number) {
		if (editorTabs.tabs.length <= 1) {
			void dialogs.showMessage('You cannot delete the last tab!', 'Error', 'none');
			return;
		}
		const tab = editorTabs.find(tabId);
		if (!tab) return;
		const finish = () => {
			void tabsService.delete(tab.name);
			aceApis.delete(tabId);
			openedTabs = openedTabs.filter((id) => id !== tabId);
			editorTabs.remove(tabId);
		};
		if (settings.value.tabClosingPrompt) {
			void dialogs
				.confirm(`Are you sure you want to close ${tab.name}?`, 'Confirm', 'warning')
				.then((yes) => {
					if (yes) finish();
				});
		} else {
			finish();
		}
	}

	async function clearTabs() {
		if (settings.value.tabClosingPrompt) {
			const yes = await dialogs.confirm(
				'Are you sure you want to close all tabs?',
				'Confirm',
				'warning'
			);
			if (!yes) return;
		}
		aceApis.clear();
		openedTabs = [];
		editorTabs.init([]);
		await tabsService.clear();
	}

	async function renameTab() {
		const tab = editorTabs.selected;
		if (!tab) return;
		const current = tab.name;
		const result = await dialogs.prompt(
			'Enter new name for the tab (max 20 characters):',
			'Rename Tab',
			current
		);
		if (result === null) return;
		const name = result.trim();
		if (!name || name === current) return;
		if (name.length > 20) {
			await dialogs.showMessage(
				'The new tab name exceeds the 20-character limit. Please choose a shorter name.',
				'Rename Tab',
				'warning'
			);
			return;
		}
		if (editorTabs.tabs.some((other) => other.id !== tab.id && other.name === name)) {
			await dialogs.showMessage(
				'A tab with this name already exists. Please choose a different name.',
				'Rename Tab',
				'warning'
			);
			return;
		}
		const content = tabText(tab.id);
		tab.content = content;
		editorTabs.rename(tab.id, name);
		const tabs = editorTabs.tabs;
		const index = tabs.findIndex((other) => other.id === tab.id);
		if (index > 0) {
			const [moved] = tabs.splice(index, 1);
			tabs.unshift(moved);
		}
		try {
			await tabsService.rename(current, name);
			await tabsService.save({ name, content, fileName: name });
		} catch (error) {
			await dialogs.showMessage(message(error), 'Rename Tab', 'error');
		}
	}

	async function saveTab() {
		const tab = editorTabs.selected;
		if (!tab) return;
		const content = tabText(tab.id);
		if (!content.trim()) return;
		try {
			await tabsService.save({ name: tab.name, content, fileName: tab.name });
			await dialogs.showMessage('Tab content saved successfully!', 'Save Tab', 'info');
		} catch (error) {
			await dialogs.showMessage(message(error), 'Save Tab', 'error');
		}
	}

	function openWindow(kind: string) {
		void system.openWindow(kind).catch((error) => {
			void dialogs.showMessage(message(error), 'Synapse X', 'error');
		});
	}

	function tabMenu(event: MouseEvent, tabId: number) {
		editorTabs.select(tabId);
		menu = {
			x: Math.min(event.clientX, window.innerWidth - 180),
			y: Math.min(event.clientY, window.innerHeight - 100),
			items: [
				{ label: 'Save Tab', action: () => void saveTab() },
				{ label: 'Rename Tab', action: () => void renameTab() },
				{ label: 'Clear Tabs', action: () => void clearTabs() }
			]
		};
	}

	async function executeSource(source: string) {
		try {
			await backend.executeSelected(source);
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'info');
		}
	}

	function loadScriptIntoEditor(name: string, content: string) {
		const base = name.replace(/\.(lua|luau|txt)$/i, '');
		editorTabs.add(base, content);
	}

	async function openScriptFile(name: string) {
		try {
			const content = await scriptsService.read(name);
			loadScriptIntoEditor(name, content);
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function executeScriptFile(name: string) {
		try {
			const content = await scriptsService.read(name);
			await executeSource(content);
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function loadIntoActiveEditor(content: string) {
		const tab = editorTabs.selected;
		const api = tab ? aceApis.get(tab.id) : undefined;
		if (!tab || !api) {
			await dialogs.showMessage('Open an editor tab first.', 'Synapse X', 'info');
			return;
		}
		api.setText(content);
		tab.content = content;
	}

	async function newScript() {
		let suggested = 'New Script.lua';
		for (let number = 2; scriptItems.some((name) => name.toLowerCase() === suggested.toLowerCase()); number += 1) {
			suggested = `New Script ${number}.lua`;
		}
		const result = await dialogs.prompt('Name the new script:', 'New Script', suggested);
		if (result === null) return;
		let name = result.trim();
		if (!name) return;
		if (/[<>:"/\\|?*\u0000-\u001f]/.test(name)) name = '';
		if (name && !/\.[^.]+$/.test(name)) name += '.lua';
		if (!name) {
			await dialogs.showMessage(
				'Use a file name ending in .lua, .luau, or .txt.',
				'New Script',
				'warning'
			);
			return;
		}
		try {
			await scriptsService.create(name);
			await refreshScripts(name);
			editorTabs.add(name.replace(/\.(lua|luau|txt)$/i, ''), '');
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function renameScript() {
		const selected = scriptItems[scriptSelected];
		if (!selected) return;
		const result = await dialogs.prompt('New file name:', 'Rename Script', selected);
		if (result === null) return;
		let name = result.trim();
		if (!name) return;
		if (/[<>:"/\\|?*\u0000-\u001f]/.test(name)) name = '';
		if (name && !/\.[^.]+$/.test(name)) {
			const extension = selected.match(/\.[^.]+$/)?.[0] ?? '.lua';
			name += extension;
		}
		if (!name) {
			await dialogs.showMessage(
				'Use a file name ending in .lua, .luau, or .txt.',
				'Rename Script',
				'warning'
			);
			return;
		}
		try {
			await scriptsService.rename(selected, name);
			await refreshScripts(name);
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function deleteScript() {
		const selected = scriptItems[scriptSelected];
		if (!selected) return;
		const yes = await dialogs.confirm(
			`Move ${selected} to the Recycle Bin?`,
			'Delete Script',
			'warning'
		);
		if (!yes) return;
		try {
			await scriptsService.delete(selected);
			await refreshScripts();
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	function scriptMenu(event: MouseEvent, index: number) {
		const has = index >= 0 && index < scriptItems.length;
		menu = {
			x: Math.min(event.clientX, window.innerWidth - 190),
			y: Math.min(event.clientY, window.innerHeight - 240),
			items: [
				{
					label: 'Execute',
					disabled: !has,
					action: () => has && void executeScriptFile(scriptItems[index])
				},
				{
					label: 'Load Into Editor',
					disabled: !has,
					action: () =>
						has &&
						void scriptsService
							.read(scriptItems[index])
							.then((content) => loadIntoActiveEditor(content))
							.catch((error) => void dialogs.showMessage(message(error), 'Synapse X', 'error'))
				},
				{ separator: true },
				{ label: 'New Script', action: () => void newScript() },
				{ label: 'Rename', disabled: !has, action: () => has && void renameScript() },
				{ label: 'Delete', disabled: !has, action: () => has && void deleteScript() },
				{ separator: true },
				{ label: 'Open Scripts Folder', action: () => void scriptsService.openScriptsFolder() },
				{ label: 'Refresh', action: () => void refreshScripts() }
			]
		};
	}

	async function executeClicked() {
		const text = activeText();
		if (text === null) {
			await dialogs.showMessage('Element not found or script returned null.', 'Synapse X', 'info');
			return;
		}
		if (!text.trim()) return;
		await executeSource(text);
	}

	async function clearClicked() {
		const tab = editorTabs.selected;
		if (!tab) return;
		const api = aceApis.get(tab.id);
		if (!api) return;
		if (settings.value.clearEditorPrompt) {
			const yes = await dialogs.confirm('Are you sure you want to clear this editor?', 'Confirm', 'warning');
			if (!yes) return;
		}
		api.clear();
		tab.content = '';
	}

	async function openFileClicked() {
		const path = await openDialog({ multiple: false, filters: OPEN_FILTERS, title: 'Open Script File' });
		if (!path || Array.isArray(path)) return;
		try {
			const content = await scriptsService.readFile(path);
			const tab = editorTabs.selected;
			const api = tab ? aceApis.get(tab.id) : undefined;
			if (!tab || !api) {
				await dialogs.showMessage('No active web view found to set the text.', 'Synapse X', 'info');
				return;
			}
			api.setText(content);
			tab.content = content;
		} catch (error) {
			await dialogs.showMessage(`Error executing script: ${message(error)}`, 'Synapse X', 'error');
		}
	}

	async function executeFileClicked() {
		const path = await openDialog({
			multiple: false,
			filters: OPEN_FILTERS,
			title: 'Execute Script File'
		});
		if (!path || Array.isArray(path)) return;
		try {
			const content = await scriptsService.readFile(path);
			await executeSource(content);
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function saveFileClicked() {
		const text = activeText();
		if (text === null) return;
		const path = await saveDialog({
			defaultPath: scriptsFolder || undefined,
			filters: SAVE_FILTERS,
			title: 'Save Script File'
		});
		if (!path) return;
		try {
			await scriptsService.writeFile(path, text);
			await dialogs.showMessage('File saved successfully!', 'Success', 'info');
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function attachClicked() {
		try {
			const runtimes = await backend.discoverRuntimes();
			if (runtimes.length === 0) {
				await dialogs.showMessage('Open the Synapse X game first.', 'Synapse X', 'info');
				return;
			}
			for (const runtime of runtimes) {
				const result = await backend.attach(runtime.pid);
				if (!result.success) {
					await dialogs.showMessage(result.message, 'Synapse X', 'error');
				}
			}
		} catch (error) {
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function saveEverything() {
		for (const tab of editorTabs.tabs) {
			const content = tabText(tab.id);
			tab.content = content;
			if (content.trim()) {
				await tabsService.save({ name: tab.name, content, fileName: tab.name });
			}
		}
		await settings.save();
	}

	let exiting = false;

	async function exitFlow() {
		if (exiting) return;
		exiting = true;
		try {
			await saveEverything();
			await system.exitApp();
		} catch (error) {
			exiting = false;
			await dialogs.showMessage(message(error), 'Synapse X', 'error');
		}
	}

	async function closeClicked() {
		const yes = await dialogs.confirm(`Are you sure you want to close ${theme.exploitName}?`, 'Confirm Exit', 'warning');
		if (yes) await exitFlow();
	}

	async function checkUpdates() {
		await update.check();
	}

	onMount(() => {
		applyRandomWindowTitle();
		const unlisteners: (() => void)[] = [];
		let disposed = false;
		(async () => {
			await Promise.all([theme.load(), settings.load(), clients.load()]);
			if (disposed) return;
			unlisteners.push(await settings.listenForChanges());
			unlisteners.push(await clients.listenForChanges());
			unlisteners.push(
				await listen('main-close-requested', () => {
					void exitFlow();
				})
			);
			const saved = await tabsService.list();
			if (disposed) return;
			customEditorHtml = await settingsService.editorHtml();
			editorTabs.init(saved);
			scriptsFolder = await scriptsService.folder();
			await refreshScripts();
			void checkUpdates();
		})();
		const interval = setInterval(() => void refreshScripts(), 1000);
		const onResize = () => (viewportWidth = window.innerWidth);
		window.addEventListener('resize', onResize);
		return () => {
			disposed = true;
			clearInterval(interval);
			window.removeEventListener('resize', onResize);
			for (const un of unlisteners) un();
		};
	});
</script>

<div class="form fade-in" {style}>
	<Background />
	<TitleBar
		title={theme.appTitle}
		logo={theme.logoFor('SynapseX', logo)}
		logoLeft={4}
		logoTop={4}
		titleLeft={33}
		titleWidth={titleWidth}
		buttons={[
			{
				text: 'M',
				right: 26,
				onclick: () => getCurrentWindow().toggleMaximize(),
				aria: 'Maximize'
			},
			{
				text: '_',
				right: 52,
				onclick: () => getCurrentWindow().minimize(),
				aria: 'Minimize'
			},
			{ text: 'X', right: 0, onclick: () => void closeClicked(), aria: 'Close' }
		]}
	/>
	<div class="content">
		<div class="back-panel">
			<TabStrip
				tabs={editorTabs.tabs}
				selectedId={editorTabs.selectedId}
				onselect={(id) => editorTabs.select(id)}
				onclose={closeTab}
				onadd={() => editorTabs.add()}
				oncontextmenu={tabMenu}
			/>
			<div class="tab-page">
				{#each editorTabs.tabs as tab (tab.id)}
					{#if openedTabs.includes(tab.id)}
						<div class={tab.id === editorTabs.selectedId ? 'editor-slot active' : 'editor-slot'}>
							<AceEditor
								initialContent={tab.content}
								themeName={settings.value.editorTheme}
								customHtml={customEditorHtml}
								opacity={theme.user.editorOpacity}
								onregister={(api) => aceApis.set(tab.id, api)}
							/>
						</div>
					{/if}
				{/each}
			</div>
		</div>
		<div class="script-box">
			<WinListBox
				items={scriptItems}
				bind:selectedIndex={scriptSelected}
				itemHeight={15}
				background="var(--list-bg)"
				color="var(--list-fg)"
				onselect={(index) => (scriptSelected = index)}
				onactivate={(index) => void openScriptFile(scriptItems[index])}
				oncontextmenu={scriptMenu}
			/>
		</div>
	</div>
	<div class="button-row">
		<FlatButton label="Execute" onclick={executeClicked} width={100} height={35} />
		<FlatButton label="Clear" onclick={clearClicked} width={100} height={35} />
		<FlatButton label="Open File" onclick={openFileClicked} width={100} height={35} />
		<FlatButton label="Execute File" onclick={executeFileClicked} width={100} height={35} />
		<FlatButton label="Save File" onclick={saveFileClicked} width={100} height={35} />
		<FlatButton label="Options" onclick={() => openWindow('options')} width={100} height={35} />
		<div class="spacer"></div>
		<FlatButton label={clients.hasClients ? 'Attached' : 'Attach'} onclick={attachClicked} width={95} height={35} />
		<FlatButton label="Script Hub" onclick={() => openWindow('scripthub')} width={95} height={35} />
	</div>
	<ResizeBorder width={10} />
	{#if menu}
		<ContextMenu x={menu.x} y={menu.y} items={menu.items} onclose={() => (menu = null)} />
	{/if}
	<UpdatePromptHost />
</div>

<style>
	.form {
		position: relative;
		width: 100vw;
		height: 100vh;
		overflow: hidden;
		background: var(--form-bg);
		display: flex;
		flex-direction: column;
	}
	.content {
		flex: 1;
		min-height: 0;
		margin-top: 31px;
		display: grid;
		grid-template-columns: 1fr 135px;
		column-gap: 6px;
		padding: 5px 4px 0 4px;
	}
	.back-panel {
		min-width: 0;
		margin-top: 1px;
		display: flex;
		flex-direction: column;
		overflow: hidden;
		background: var(--panel-bg);
	}
	.tab-page {
		position: relative;
		flex: 1;
		min-height: 0;
		background: transparent;
	}
	.editor-slot {
		position: absolute;
		inset: 0;
		display: none;
	}
	.editor-slot.active {
		display: block;
	}
	.script-box {
		min-height: 0;
		display: flex;
	}
	.script-box :global(.list) {
		flex: 1;
	}
	.button-row {
		flex: none;
		height: 35px;
		margin: 6px 4px 4px 4px;
		display: flex;
		gap: 6px;
	}
	.spacer {
		flex: 1;
	}
</style>
