<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import Background from '../lib/components/layout/Background.svelte';
	import ClientPanel from '../lib/components/client/ClientPanel.svelte';
	import { clients } from '../lib/stores/clients.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/logo-form.png';

	let style = $derived(theme.styleString('ClientManager'));

	onMount(() => {
		applyRandomWindowTitle();
		let unlisten: (() => void) | undefined;
		Promise.all([theme.load(), settings.load(), clients.load()]).then(async () => {
			unlisten = await clients.listenForChanges();
		});
		return () => unlisten?.();
	});

	function remove(pid: number) {
		// The backend already emits the updated list after a kill.
		void pid;
	}
</script>

<div class="form fade-in" {style}>
	<Background />
	<TitleBar
		title={` ${theme.exploitName} - Client Manager`}
		logo={theme.logoFor('ClientManager', logo)}
		logoLeft={4}
		logoTop={4}
		titleLeft={33}
		titleWidth={441}
		buttons={[
			{ text: 'X', right: 0, onclick: () => getCurrentWindow().close(), aria: 'Close' }
		]}
	/>
	<div class="main">
		<div class="stack" style:height={`${clients.entries.length * 110 + 10}px`}>
			{#each clients.entries as client, index (client.pid)}
				<div class="slot" style:top={`${10 + index * 110}px`}>
					<ClientPanel
						pid={client.pid}
						enabled={client.selected}
						onset={(pid, selected) => clients.setSelected(pid, selected)}
						onremove={remove}
					/>
				</div>
			{/each}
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
		width: 476px;
		height: 451px;
		background: var(--main-panel-bg);
		overflow-y: auto;
		overflow-x: hidden;
		scrollbar-width: thin;
		scrollbar-color: var(--button-bg) transparent;
	}
	.stack {
		position: relative;
		width: 100%;
	}
	.slot {
		position: absolute;
		left: 3px;
	}
	.main::-webkit-scrollbar {
		width: 17px;
	}
	.main::-webkit-scrollbar-track {
		background: transparent;
	}
	.main::-webkit-scrollbar-thumb {
		background: var(--button-bg);
		border: 2px solid transparent;
		background-clip: padding-box;
	}
</style>
