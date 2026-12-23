<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import Background from '../lib/components/layout/Background.svelte';
	import WinListBox from '../lib/components/controls/WinListBox.svelte';
	import WinTextBox from '../lib/components/controls/WinTextBox.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import { dialogs } from '../lib/stores/dialogs.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { scriptbloxService } from '../lib/services/scripthub';
	import { backend } from '../lib/services/backend';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import type { ScriptbloxPage, ScriptbloxScript } from '../types/scriptblox';
	import logo from '../assets/logo-form.png';

	let style = $derived(theme.styleString('ScriptHub'));
	let query = $state('');
	let items = $state<ScriptbloxScript[]>([]);
	let selectedIndex = $state(-1);
	let currentPage = $state<ScriptbloxPage | null>(null);
	let pageLabel = $state('1 / 1');
	let description = $state('');
	let imageData = $state<string | null>(null);
	let loading = $state(false);
	let executing = $state(false);
	let requestSerial = 0;
	let selectionSerial = 0;

	let listLabels = $derived(
		items.map((script) =>
			script.gameName.trim() ? `${script.title} — ${script.gameName}` : script.title
		)
	);

	function message(error: unknown): string {
		return error instanceof Error ? error.message : String(error);
	}

	function describe(script: ScriptbloxScript): string {
		let details =
			`${script.title}\n` +
			`${script.gameName}  •  ${script.views} views\n` +
			`${script.isVerified ? 'Verified' : 'Unverified'}` +
			`${script.requiresKey ? '  •  Key required' : ''}` +
			`${script.isPatched ? '  •  Patched' : ''}`;
		if (script.features.trim()) details += `\n\n${script.features}`;
		return details;
	}

	async function loadPage(page: number) {
		const serial = ++requestSerial;
		loading = true;
		items = [];
		selectedIndex = -1;
		imageData = null;
		description = 'Loading ScriptBlox scripts…';
		pageLabel = `${page} / …`;
		try {
			const result = query.trim()
				? await scriptbloxService.search(query, page)
				: await scriptbloxService.browse(page);
			if (serial !== requestSerial) return;
			currentPage = result;
			items = result.scripts;
			pageLabel = `${result.page} / ${Math.max(1, result.totalPages)}`;
			if (items.length > 0) {
				selectedIndex = 0;
				void showSelection(items[0]);
			} else {
				description = 'No ScriptBlox scripts found.';
			}
		} catch (error) {
			if (serial === requestSerial) {
				description = `Could not load ScriptBlox scripts: ${message(error)}`;
			}
		} finally {
			if (serial === requestSerial) loading = false;
		}
	}

	async function showSelection(script: ScriptbloxScript) {
		const serial = ++selectionSerial;
		imageData = null;
		description = describe(script);
		let detail: ScriptbloxScript | null = null;
		try {
			detail = await scriptbloxService.get(script.id);
			if (serial !== selectionSerial) return;
			description = describe(detail);
		} catch (error) {
			if (serial === selectionSerial) {
				description = `${describe(script)}\nDetails unavailable: ${message(error)}`;
			}
		}
		const image = script.imageUri ?? detail?.imageUri;
		if (!image) return;
		try {
			const data = await scriptbloxService.image(image);
			if (serial === selectionSerial) imageData = data;
		} catch {
			/* ScriptHub.LoadImageAsync swallows image errors. */
		}
	}

	function select(index: number) {
		if (index < 0 || index >= items.length) return;
		selectedIndex = index;
		void showSelection(items[index]);
	}

	async function execute() {
		if (executing) return;
		const selected = items[selectedIndex];
		if (!selected) {
			await dialogs.showMessage('Select a script first.', 'Script Hub', 'info');
			return;
		}
		executing = true;
		try {
			const source = await scriptbloxService.raw(selected.id);
			if (!source.trim()) throw new Error('The selected script is empty.');
			await backend.executeSelected(source);
		} catch (error) {
			const text = message(error);
			await dialogs.showMessage(
				text,
				'Script Hub',
				text.includes('Select an attached game client') ? 'info' : 'error'
			);
		} finally {
			executing = false;
		}
	}

	onMount(() => {
		applyRandomWindowTitle();
		void theme.load();
		void settings.load();
		void loadPage(1);
	});

	const close = () => getCurrentWindow().close();
	const minimize = () => getCurrentWindow().minimize();
</script>

<div class="form fade-in" {style}>
	<Background />
	<TitleBar
		title={`${theme.exploitName} - Script Hub`}
		logo={theme.logoFor('ScriptHub', logo)}
		logoLeft={3}
		logoTop={3}
		titleLeft={35}
		titleWidth={390}
		buttons={[{ text: '_', right: 0, onclick: minimize, aria: 'Minimize' }]}
	/>
	<div class="search">
		<WinTextBox
			bind:value={query}
			placeholder="Search scripts"
			width={221}
			height={25}
			border
			background="var(--list-bg)"
			color="var(--list-fg)"
			onkeydown={(event) => {
				if (event.key === 'Enter') {
					event.preventDefault();
					void loadPage(1);
				}
			}}
		/>
	</div>
	<div class="search-button">
		<FlatButton
			label="Search"
			onclick={() => loadPage(1)}
			disabled={loading}
			width={74}
			height={27}
			fontSize="8pt"
		/>
	</div>
	<div class="hub-list">
		<WinListBox
			items={listLabels}
			bind:selectedIndex={selectedIndex}
			itemHeight={18}
			background="var(--list-bg)"
			color="var(--list-fg)"
			onselect={select}
		/>
	</div>
	<div class="pager">
		<FlatButton
			label="<"
			onclick={() => currentPage && currentPage.page > 1 && loadPage(currentPage.page - 1)}
			disabled={loading || !currentPage || currentPage.page <= 1}
			width={28}
			height={25}
			fontSize="8pt"
		/>
		<div class="page-label">{pageLabel}</div>
		<FlatButton
			label=">"
			onclick={() => currentPage?.nextPage && loadPage(currentPage.nextPage)}
			disabled={loading || !currentPage?.nextPage}
			width={28}
			height={25}
			fontSize="8pt"
		/>
	</div>
	<div class="display">
		{#if imageData}
			<img src={imageData} alt="" />
		{/if}
	</div>
	<div class="description">{description}</div>
	<div class="execute">
		<FlatButton label="Execute" onclick={execute} disabled={executing} width={145} height={26} fontSize="8pt" />
	</div>
	<div class="close">
		<FlatButton label="Close" onclick={close} width={145} height={26} fontSize="8pt" />
	</div>
</div>

<style>
	.form {
		position: relative;
		width: 100vw;
		height: 100vh;
		overflow: hidden;
		background: var(--form-bg);
	}
	.search {
		position: absolute;
		left: 151px;
		top: 40px;
	}
	.search-button {
		position: absolute;
		left: 378px;
		top: 39px;
		border: 1px solid #000000;
	}
	.hub-list {
		position: absolute;
		left: 12px;
		top: 73px;
		width: 133px;
		height: 270px;
		display: flex;
		overflow: hidden;
	}
	.hub-list :global(.list) {
		flex: 1;
		width: 100%;
		height: 100%;
		min-height: 0;
	}
	.pager {
		position: absolute;
		left: 12px;
		top: 348px;
		display: flex;
		align-items: center;
		gap: 2px;
	}
	.pager :global(button) {
		border: 1px solid #000000;
	}
	.page-label {
		width: 73px;
		height: 20px;
		display: flex;
		align-items: center;
		justify-content: center;
		color: var(--list-fg);
		font-size: 9pt;
	}
	.display {
		position: absolute;
		left: 151px;
		top: 73px;
		width: 301px;
		height: 150px;
		overflow: hidden;
	}
	.display img {
		width: 100%;
		height: 100%;
		object-fit: fill;
	}
	.description {
		position: absolute;
		left: 151px;
		top: 229px;
		width: 301px;
		height: 113px;
		overflow-y: auto;
		overflow-x: hidden;
		white-space: pre-wrap;
		word-break: break-word;
		background: var(--rich-bg);
		color: var(--rich-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		line-height: 1.25;
		padding: 2px;
		user-select: text;
		scrollbar-width: thin;
		scrollbar-color: #3d3d3d #1e1e1e;
	}
	.execute {
		position: absolute;
		left: 151px;
		top: 348px;
	}
	.close {
		position: absolute;
		left: 307px;
		top: 348px;
	}
</style>
