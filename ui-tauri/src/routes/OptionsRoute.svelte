<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import WinCheckBox from '../lib/components/controls/WinCheckBox.svelte';
	import WinComboBox from '../lib/components/controls/WinComboBox.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import { dialogs } from '../lib/stores/dialogs.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { scriptsService } from '../lib/services/scripts';
	import { backend, system } from '../lib/services/backend';
	import { settingsService } from '../lib/services/settings';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/syn2_JoE_icon.png';

	const EDITOR_THEMES = [
		'tomorrow_night_eighties',
		'tomorrow_night',
		'tomorrow_night_blue',
		'tomorrow_night_bright',
		'chrome',
		'clouds',
		'crimson_editor',
		'dawn',
		'dreamweaver',
		'eclipse',
		'github',
		'iplastic',
		'katzenmilch',
		'kuroir',
		'solarized_light',
		'sqlserver',
		'textmate',
		'tomorrow',
		'xcode',
		'ambiance',
		'chaos',
		'clouds_midnight',
		'cobalt',
		'dracula',
		'gob',
		'gruvbox',
		'idle_fingers',
		'kr_theme',
		'merbivore',
		'merbivore_soft',
		'mono_industrial',
		'monokai',
		'pastel_on_dark',
		'solarized_dark',
		'terminal',
		'twilight'
	];

	let style = $derived(theme.styleString('Options'));
	let themeItems = $derived.by(() => {
		const custom = (theme.data as Record<string, unknown>)['Editor Themes'];
		if (Array.isArray(custom) && custom.length > 0) {
			return custom.map((item) => String(item));
		}
		return EDITOR_THEMES;
	});

	onMount(() => {
		applyRandomWindowTitle();
		let unlisten: (() => void) | undefined;
		Promise.all([theme.load(), settings.load()]).then(async () => {
			unlisten = await settings.listenForChanges();
		});
		return () => unlisten?.();
	});

	function update(patch: Parameters<typeof settings.update>[0]) {
		void settings.update(patch);
	}

	async function reset() {
		const yes = await dialogs.confirm(
			'Are you sure you want to reset the settings? This will delete the settings.txt file and restart the program.',
			'Confirm Reset',
			'warning'
		);
		if (yes) await settingsService.reset();
	}
</script>

<div class="form fade-in" {style}>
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
				onchange={(value) => update({ autoInject: value })}
			/>
		</div>
		<div class="row" style:top="42px">
			<WinCheckBox
				label="                                         Unlock FPS"
				checked={settings.value.unlockFps}
				onchange={(value) => update({ unlockFps: value })}
			/>
		</div>
		<div class="row" style:top="72px">
			<WinCheckBox
				label="                          Clear Editor Prompt"
				checked={settings.value.clearEditorPrompt}
				onchange={(value) => update({ clearEditorPrompt: value })}
			/>
		</div>
		<div class="row" style:top="102px">
			<WinCheckBox
				label="                           Tab Closing Prompt"
				checked={settings.value.tabClosingPrompt}
				onchange={(value) => update({ tabClosingPrompt: value })}
			/>
		</div>
		<div class="row" style:top="132px">
			<WinCheckBox
				label="                                            Top Most"
				checked={settings.value.topMost}
				onchange={(value) => update({ topMost: value })}
			/>
		</div>
		<div class="row" style:top="162px">
			<WinCheckBox
				label="                                         Show Console"
				checked={settings.value.consoleEnabled}
				onchange={(value) => update({ consoleEnabled: value })}
			/>
		</div>
		<div class="row" style:top="192px">
			<WinCheckBox
				label="                                         Enable Synapse MCP"
				checked={settings.value.mcpEnabled}
				onchange={(value) => update({ mcpEnabled: value })}
			/>
		</div>
		<div class="absolute" style:left="50px" style:top="220px">
			<FlatButton
				label="Client Manager"
				onclick={() => {
					void backend.refreshClients();
					void system.openWindow('clientmanager');
				}}
				width={205}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="theme-label" style:top="261px">Editor Theme</div>
		<div class="absolute" style:left="17px" style:top="279px">
			<WinComboBox
				items={themeItems}
				value={settings.value.editorTheme}
				onchange={(value) => update({ editorTheme: value })}
				width={273}
				height={24}
			/>
		</div>
		<div class="absolute" style:left="17px" style:top="311px">
			<FlatButton
				label="Auto Exec"
				onclick={() => scriptsService.openFolder('autoexec')}
				width={132}
				height={26}
				fontSize="8pt"
			/>
		</div>
		<div class="absolute" style:left="158px" style:top="311px">
			<FlatButton
				label="Workspace"
				onclick={() => scriptsService.openFolder('workspace')}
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
