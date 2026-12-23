<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import { writeText } from '@tauri-apps/plugin-clipboard-manager';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import Background from '../lib/components/layout/Background.svelte';
	import ResizeBorder from '../lib/components/layout/ResizeBorder.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import ConsoleLog from '../lib/console/ConsoleLog.svelte';
	import { copyText } from '../lib/console/format';
	import { consoleLog } from '../lib/stores/console.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/syn2_JoE_icon.png';

	let viewportWidth = $state(window.innerWidth);
	let titleWidth = $derived(Math.max(0, viewportWidth - 66));

	onMount(() => {
		applyRandomWindowTitle();
		void theme.load();
		const onResize = () => (viewportWidth = window.innerWidth);
		window.addEventListener('resize', onResize);
		let unlisten: (() => void)[] = [];
		consoleLog.listenForEntries().then((un) => {
			unlisten = un;
		});
		return () => {
			window.removeEventListener('resize', onResize);
			for (const un of unlisten) un();
		};
	});

	async function copyAll() {
		const text = copyText(consoleLog.entries);
		if (!text) return;
		try {
			await writeText(text);
		} catch {
			/* Clipboard access can fail while another process owns it. */
		}
	}
</script>

<div class="form fade-in">
	<Background />
	<TitleBar
		title={`${theme.exploitName} - Console`}
		logo={logo}
		logoLeft={4}
		logoTop={4}
		titleLeft={33}
		titleWidth={titleWidth}
		buttons={[
			{
				text: '_',
				right: 0,
				onclick: () => getCurrentWindow().minimize(),
				aria: 'Minimize'
			}
		]}
	/>
	<div class="main">
		<div class="log-container">
			<ConsoleLog />
		</div>
		<div class="copy">
			<FlatButton label="Copy All" onclick={copyAll} width={100} height={35} />
		</div>
		<div class="clear">
			<FlatButton label="Clear" onclick={() => consoleLog.clear()} width={100} height={35} />
		</div>
	</div>
	<ResizeBorder width={6} />
</div>

<style>
	.form {
		position: relative;
		width: 100vw;
		height: 100vh;
		overflow: hidden;
		background: var(--console-shell);
		--topbar-bg: var(--console-topbar);
		--button-hover: var(--console-hover);
		--button-press: var(--console-press);
	}
	.main {
		position: absolute;
		left: 12px;
		top: 37px;
		right: 12px;
		bottom: 12px;
		background: var(--console-panel);
	}
	.log-container {
		position: absolute;
		left: 12px;
		top: 12px;
		right: 12px;
		bottom: 57px;
		background: var(--console-panel);
	}
	.copy {
		position: absolute;
		left: 12px;
		top: calc(100% - 47px);
	}
	.clear {
		position: absolute;
		left: 118px;
		top: calc(100% - 47px);
	}
</style>
