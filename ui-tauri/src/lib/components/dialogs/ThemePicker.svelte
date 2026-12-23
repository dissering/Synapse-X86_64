<script lang="ts">
	import { onDestroy } from 'svelte';
	import WinComboBox from '../controls/WinComboBox.svelte';
	import FlatButton from '../controls/FlatButton.svelte';
	import { dialogs } from '../../stores/dialogs.svelte';
	import { settings } from '../../stores/settings.svelte';
	import { theme, ACE_THEMES, normalizeTheme } from '../../stores/theme.svelte';
	import { pickBackgroundMedia } from '../../services/theme';
	import { DEFAULT_SETTINGS, DEFAULT_THEME_SETTINGS } from '../../../types/settings';

	let { open = $bindable(false) }: { open?: boolean } = $props();

	let draft = $state({ ...DEFAULT_THEME_SETTINGS });
	let editorDraft = $state(DEFAULT_SETTINGS.editorTheme);
	let busy = $state(false);
	let wasOpen = false;

	// Opening snapshots the saved theme into a draft; every edit previews
	// immediately through the theme store and is only persisted on Apply.
	$effect(() => {
		if (open && !wasOpen) {
			draft = normalizeTheme(settings.value.theme);
			editorDraft = settings.value.editorTheme;
			theme.preview = draft;
		} else if (!open && wasOpen) {
			theme.preview = null;
		}
		wasOpen = open;
	});

	// A route change while the picker is open must not leave a draft theme
	// applied to the next route.
	onDestroy(() => {
		theme.preview = null;
	});

	function close() {
		open = false;
	}

	function reset() {
		draft = { ...DEFAULT_THEME_SETTINGS };
		editorDraft = DEFAULT_SETTINGS.editorTheme;
		theme.preview = draft;
	}

	function removeBackground() {
		draft.backgroundPath = '';
		theme.preview = draft;
	}

	function message(error: unknown): string {
		return error instanceof Error ? error.message : String(error);
	}

	async function chooseBackground() {
		if (busy) return;
		busy = true;
		try {
			const stored = await pickBackgroundMedia();
			if (!stored) return;
			draft.backgroundPath = stored;
			theme.preview = draft;
		} catch (error) {
			await dialogs.showMessage(message(error), 'Theme', 'error');
		} finally {
			busy = false;
		}
	}

	async function apply() {
		try {
			await settings.update({ theme: { ...draft }, editorTheme: editorDraft });
			theme.preview = null;
			close();
		} catch (error) {
			await dialogs.showMessage(message(error), 'Theme', 'error');
		}
	}

	function fileName(path: string): string {
		return path.split(/[\\/]/).pop() || path;
	}
</script>

{#if open}
	<div class="overlay" role="presentation">
		<div class="dialog" role="dialog" aria-modal="true" aria-label="Theme">
			<div class="titlebar">
				<span>Theme</span>
				<button class="title-close" type="button" aria-label="Close" onclick={close}>X</button>
			</div>
			<div class="body">
				<div class="field">
					<span class="label">Background</span>
					<div class="row">
						<FlatButton
							label={busy ? 'Working...' : 'Choose Background...'}
							onclick={chooseBackground}
							width={190}
							height={24}
							fontSize="8pt"
						/>
						<FlatButton
							label="Remove"
							onclick={removeBackground}
							disabled={!draft.backgroundPath}
							width={70}
							height={24}
							fontSize="8pt"
						/>
					</div>
					<span class="hint">
						{draft.backgroundPath ? fileName(draft.backgroundPath) : 'None - solid colour'}
					</span>
				</div>

				<label class="field">
					<span class="label">Background opacity <b>{draft.backgroundOpacity}%</b></span>
					<input type="range" min="0" max="100" step="1" bind:value={draft.backgroundOpacity} />
				</label>

				<div class="field">
					<span class="label">Dim overlay</span>
					<div class="row">
						<input class="swatch" type="color" bind:value={draft.dimColor} aria-label="Dim colour" />
						<input
							class="slider"
							type="range"
							min="0"
							max="100"
							step="1"
							bind:value={draft.dimOpacity}
							aria-label="Dim opacity"
						/>
						<span class="value">{draft.dimOpacity}%</span>
					</div>
				</div>

				<div class="field">
					<span class="label">Surface opacity</span>
					<div class="opacity-grid">
						<label>
							<span>Window <b>{draft.formOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.formOpacity} />
						</label>
						<label>
							<span>Title bars <b>{draft.topbarOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.topbarOpacity} />
						</label>
						<label>
							<span>Panels <b>{draft.panelOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.panelOpacity} />
						</label>
						<label>
							<span>Buttons <b>{draft.buttonOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.buttonOpacity} />
						</label>
						<label>
							<span>Lists <b>{draft.listOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.listOpacity} />
						</label>
						<label>
							<span>Tabs <b>{draft.tabOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.tabOpacity} />
						</label>
						<label>
							<span>Inputs / text <b>{draft.inputOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.inputOpacity} />
						</label>
						<label>
							<span>Editor <b>{draft.editorOpacity}%</b></span>
							<input type="range" min="0" max="100" step="1" bind:value={draft.editorOpacity} />
						</label>
					</div>
				</div>

				<div class="field">
					<span class="label">Accent colour</span>
					<div class="row">
						<input class="swatch" type="color" bind:value={draft.accentColor} aria-label="Accent colour" />
					</div>
				</div>

				<div class="field">
					<span class="label">Text colour</span>
					<div class="row">
						<input class="swatch" type="color" bind:value={draft.textColor} aria-label="Text colour" />
					</div>
				</div>

				<label class="field">
					<span class="label">Corner radius <b>{draft.cornerRadius}px</b></span>
					<input type="range" min="0" max="24" step="1" bind:value={draft.cornerRadius} />
				</label>

				<div class="field">
					<span class="label">Editor theme</span>
					<WinComboBox
						items={ACE_THEMES}
						value={editorDraft}
						onchange={(value) => (editorDraft = value)}
						width={260}
						height={22}
						fontSize="8pt"
					/>
				</div>
			</div>
			<div class="actions">
				<FlatButton label="Apply" onclick={apply} width={74} height={24} fontSize="8pt" />
				<FlatButton label="Reset" onclick={reset} width={74} height={24} fontSize="8pt" />
				<FlatButton label="Cancel" onclick={close} width={74} height={24} fontSize="8pt" />
			</div>
		</div>
	</div>
{/if}

<style>
	.overlay {
		position: fixed;
		inset: 31px 6px 6px 6px;
		z-index: 250;
		display: flex;
	}
	.dialog {
		flex: 1;
		display: flex;
		flex-direction: column;
		min-height: 0;
		background: var(--main-panel-bg);
		border: 1px solid #808080;
		box-shadow: 2px 2px 8px rgba(0, 0, 0, 0.45);
	}
	.titlebar {
		flex: none;
		height: 26px;
		display: flex;
		align-items: center;
		padding: 0 4px 0 8px;
		background: var(--topbar-bg);
		color: var(--title-fg);
		font-family: 'Segoe UI Semibold', 'Segoe UI', sans-serif;
		font-weight: 700;
	}
	.title-close {
		margin-left: auto;
		width: 22px;
		height: 20px;
		border: 0;
		background: transparent;
		color: inherit;
		font-family: 'Segoe UI', sans-serif;
	}
	.title-close:hover {
		background: var(--button-hover);
	}
	.body {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
		padding: 8px;
		display: flex;
		flex-direction: column;
		gap: 10px;
		scrollbar-width: thin;
		scrollbar-color: #3d3d3d #1e1e1e;
	}
	.field {
		display: flex;
		flex-direction: column;
		gap: 4px;
		color: var(--label-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
	}
	.label {
		white-space: nowrap;
	}
	.label b {
		font-weight: 400;
		opacity: 0.85;
	}
	.row {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.opacity-grid {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 6px 10px;
	}
	.opacity-grid label {
		display: flex;
		flex-direction: column;
		gap: 2px;
		font-size: 8pt;
		color: var(--label-fg);
	}
	.opacity-grid b {
		font-weight: 400;
		opacity: 0.8;
	}
	.opacity-grid input[type='range'] {
		width: 100%;
	}
	.hint {
		color: var(--label-fg);
		opacity: 0.7;
		font-size: 8pt;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.swatch {
		flex: none;
		width: 40px;
		height: 22px;
		padding: 0;
		border: 1px solid #808080;
		background: transparent;
	}
	.slider {
		flex: 1;
	}
	.value {
		width: 34px;
		text-align: right;
	}
	input[type='range'] {
		width: 100%;
		accent-color: var(--theme-accent);
	}
	.actions {
		flex: none;
		display: flex;
		justify-content: flex-end;
		gap: 6px;
		padding: 6px 8px 8px 8px;
	}
</style>
