<script lang="ts">
	import { onMount } from 'svelte';
	import { getCurrentWindow } from '@tauri-apps/api/window';
	import TitleBar from '../lib/components/layout/TitleBar.svelte';
	import WinTextBox from '../lib/components/controls/WinTextBox.svelte';
	import FlatButton from '../lib/components/controls/FlatButton.svelte';
	import { theme } from '../lib/stores/theme.svelte';
	import { settings } from '../lib/stores/settings.svelte';
	import { applyRandomWindowTitle } from '../lib/windowTitle';
	import logo from '../assets/logo-form.png';

	let key = $state('');
	let style = $derived(theme.styleString('AccountKeyPrompt'));

	onMount(async () => {
		applyRandomWindowTitle();
		await Promise.all([theme.load(), settings.load()]);
		key = settings.value.currentKey;
	});

	async function submit() {
		await settings.update({ currentKey: key });
		await getCurrentWindow().close();
	}

	const close = () => getCurrentWindow().close();
</script>

<div class="form fade-in" {style}>
	<TitleBar
		title={`${theme.exploitName} - Account Key System`}
		logo={theme.logoFor('AccountKeyPrompt', logo)}
		logoLeft={3}
		logoTop={5}
		titleLeft={131}
		titleWidth={265}
		buttons={[{ text: 'X', right: 0, onclick: close, aria: 'Close' }]}
	/>
	<div class="keybox">
		<WinTextBox
			bind:value={key}
			placeholder="Enter your account key here."
			password
			align="center"
			fontSize="12.25pt"
			fontFamily="'Segoe UI Semibold', 'Segoe UI', sans-serif"
			fontWeight="700"
			width={506}
			height={22}
			background="var(--textbox-bg)"
			color="var(--textbox-fg)"
		/>
	</div>
	<div class="send">
		<FlatButton label="OK" onclick={submit} width={248} height={33} />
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
	.keybox {
		position: absolute;
		left: 12px;
		top: 45px;
	}
	.send {
		position: absolute;
		left: 139px;
		top: 78px;
	}
</style>
