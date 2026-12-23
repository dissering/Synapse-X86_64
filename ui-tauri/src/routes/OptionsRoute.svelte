<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import Background from '../lib/components/layout/Background.svelte';
	import WinCheckBox from '../lib/components/controls/WinCheckBox.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import ThemePicker from '../lib/components/dialogs/ThemePicker.svelte';
	import { dialogs } from '../lib/stores/dialogs.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { theme, normalizeTheme } from '../lib/stores/theme.svelte';
	import { scriptsService } from '../lib/services/scripts';
	import { backend, system } from '../lib/services/backend';
	import { settingsService } from '../lib/services/settings';
	import { pickBackgroundMedia } from '../lib/services/theme';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/syn2_JoE_icon.png';

	let style = $derived(theme.styleString('Options'));
	let themePickerOpen = $state(false);

	onMount(() => {
		applyRandomWindowTitle();
		let unlisten: (() => void) | undefined;
		Promise.all([theme.load(), settings.load()]).then(async () => {
			unlisten = await settings.listenForChanges();
		});
		return () => unlisten?.();
	});

	async function update(patch: Parameters<typeof settings.update>[0]) {
		try {
			await settings.update(patch);
		} catch (error) {
			await dialogs.showMessage(
				error instanceof Error ? error.message : String(error),
				'Settings',
				'error'
			);
		}
	}

	function openWindow(kind: string) {
		void system.openWindow(kind).catch((error) => {
			void dialogs.showMessage(
				error instanceof Error ? error.message : String(error),
				'Synapse X',
				'error'
			);
		});
	}

	async function chooseBackground() {
		try {
			const stored = await pickBackgroundMedia();
			if (!stored) return;
			await settings.update({
				theme: { ...normalizeTheme(settings.value.theme), backgroundPath: stored }
			});
		} catch (error) {
			await dialogs.showMessage(
				error instanceof Error ? error.message : String(error),
				'Theme',
				'error'
			);
		}
	}

	async function reset() {
		const yes = await dialogs.confirm(
			'Are you sure you want to reset the settings? This will delete the settings.bin file and restart the program.',
			'Confirm Reset',
			'warning'
		);
		if (yes) {
			try {
				await settingsService.reset();
			} catch (error) {
				await dialogs.showMessage(
					error instanceof Error ? error.message : String(error),
					'Reset Settings',
					'error'
				);
			}
		}
	}
</script>

<div class="form fade-in" {style}>
	<Background />
	<TitleBar
		title={`${theme.exploitName} - Options`}
		logo={theme.logoFor('Options', logo)}
		logoLeft={4}
		logoTop={4}
		titleLeft={51}
		titleWidth={227}
		buttons={[
			{ text: '_', right: 26, onclick: () => getCurrentWindow().minimize(), aria: 'Minimize' },
			{ text: 'X', right: 0, onclick: () => getCurrentWindow().close(), aria: 'Close' }
		]}
	/>
	<div class="main">
		<div class="row" style:top="12px">
			<WinCheckBox
				label="                                         Auto Inject"
				checked={settings.value.autoInject}
				onchange={(value) => void update({ autoInject: value })}
			/>
		</div>
		<div class="row" style:top="42px">
			<WinCheckBox
				label="                                         Unlock FPS"
				checked={settings.value.unlockFps}
				onchange={(value) => void update({ unlockFps: value })}
			/>
		</div>
		<div class="row" style:top="72px">
			<WinCheckBox
				label="                          Clear Editor Prompt"
				checked={settings.value.clearEditorPrompt}
				onchange={(value) => void update({ clearEditorPrompt: value })}
			/>
		</div>
		<div class="row" style:top="102px">
			<WinCheckBox
				label="                           Tab Closing Prompt"
				checked={settings.value.tabClosingPrompt}
				onchange={(value) => void update({ tabClosingPrompt: value })}
			/>
		</div>
		<div class="row" style:top="132px">
			<WinCheckBox
				label="                                            Top Most"
				checked={settings.value.topMost}
				onchange={(value) => void update({ topMost: value })}
			/>
		</div>
		<div class="row" style:top="162px">
			<WinCheckBox
				label="                                         Show Console"
				checked={settings.value.consoleEnabled}
				onchange={(value) => void update({ consoleEnabled: value })}
			/>
		</div>
		<div class="row" style:top="192px">
			<WinCheckBox
				label="                                         Enable Synapse MCP"
				checked={settings.value.mcpEnabled}
				onchange={(value) => void update({ mcpEnabled: value })}
			/>
		</div>
		<div class="absolute" style:left="50px" style:top="220px">
			<FlatButton
				label="Client Manager"
				onclick={() => {
					void backend.refreshClients();
					openWindow('clientmanager');
				}}
				width={205}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="theme-label" style:top="261px">Theme</div>
		<div class="absolute" style:left="17px" style:top="279px">
			<FlatButton
				label="Choose Background..."
				onclick={chooseBackground}
				width={132}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="absolute" style:left="158px" style:top="279px">
			<FlatButton
				label="Theme Settings..."
				onclick={() => (themePickerOpen = true)}
				width={132}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="absolute" style:left="17px" style:top="311px">
			<FlatButton
				label="Auto Exec"
				onclick={() => scriptsService.openAutoexecFolder()}
				width={132}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="absolute" style:left="158px" style:top="311px">
			<FlatButton
				label="Workspace"
				onclick={() => scriptsService.openWorkspaceFolder()}
				width={132}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="absolute" style:left="50px" style:top="341px">
			<FlatButton
				label="Reset Settings"
				onclick={reset}
				width={205}
				height={26}
				fontSize="8pt"
			/>
		</div>
	</div>
	<ThemePicker bind:open={themePickerOpen} />
</div>

<style>
	.form {
		position: relative;
		width: 100vw;
		height: 100vh;
		overflow: hidden;
		background: var(--form-bg);
	}
	.main {
		position: absolute;
		left: 12px;
		top: 37px;
		width: 306px;
		height: 381px;
		background: var(--main-panel-bg);
	}
	.row {
		position: absolute;
		left: 17px;
		display: flex;
		align-items: center;
		height: 23px;
	}
	.absolute {
		position: absolute;
	}
	.theme-label {
		position: absolute;
		left: 116px;
		font-family: 'Segoe UI Semibold', 'Segoe UI', sans-serif;
		font-size: 9pt;
		font-weight: 700;
		color: var(--label-fg);
		line-height: 15px;
		white-space: nowrap;
	}
</style>
