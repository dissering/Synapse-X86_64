<script lang="ts">
	import { onMount, onDestroy } from 'svelte';
	import WinCheckBox from '../controls/WinCheckBox.svelte';
	import FlatButton from '../controls/FlatButton.svelte';
	import { backend } from '../../services/backend';
	import { dialogs } from '../../stores/dialogs.svelte';

	let {
		pid,
		enabled,
		onset,
		onremove
	}: {
		pid: number;
		enabled: boolean;
		onset: (pid: number, selected: boolean) => void;
		onremove: (pid: number) => void;
	} = $props();

	let name = $state('Synapse X game');
	let pidVisible = $state(true);
	let headshot = $state<string | null>(null);
	let screenshot = $state<string | null>(null);
	let shotWidth = $state(160);
	let shotHeight = $state(94);
	let destroyed = false;
	let timer: ReturnType<typeof setTimeout> | undefined;

	async function loadIdentity() {
		try {
			const reply = await backend.querySource(
				pid,
				'local p = game:GetService("Players").LocalPlayer\nreturn tostring(p.Name) .. "|" .. tostring(p.UserId)'
			);
			const parts = (reply ?? '').trim().replace(/^"|"$/g, '').split('|');
			if (parts.length < 2 || !parts[0].trim()) return;
			const userId = Number.parseInt(parts[1], 10);
			if (!Number.isFinite(userId)) return;
			if (destroyed) return;
			name = parts[0];
			pidVisible = false;
			const image = await backend.headshot(userId);
			if (!destroyed) headshot = image;
		} catch {
			/* Identity display is best effort; the panel keeps its defaults. */
		}
	}

	async function captureOnce() {
		if (destroyed) return;
		try {
			const image = await backend.captureClient(pid);
			if (destroyed) return;
			if (image) {
				screenshot = image;
				const imageElement = new Image();
				imageElement.src = image;
				await imageElement.decode().catch(() => undefined);
				const width = imageElement.naturalWidth || 16;
				const height = imageElement.naturalHeight || 9;
				const aspect = width / height;
				if (470 / aspect <= 100) {
					shotWidth = 470;
					shotHeight = Math.round(470 / aspect);
				} else {
					shotHeight = 100;
					shotWidth = Math.round(100 * aspect);
				}
			}
		} catch {
			/* The stream skips failed frames. */
		}
		if (!destroyed) {
			timer = setTimeout(captureOnce, screenshot ? 250 : 500);
		}
	}

	async function kill() {
		try {
			await backend.killClient(pid);
			onremove(pid);
		} catch (error) {
			await dialogs.showMessage(
				`Failed to kill process ${pid}: ${error instanceof Error ? error.message : String(error)}`,
				'Synapse X',
				'error'
			);
		}
	}

	onMount(() => {
		void loadIdentity();
		void captureOnce();
	});

	onDestroy(() => {
		destroyed = true;
		if (timer) clearTimeout(timer);
	});
</script>

<div class="panel">
	<div class="headshot">
		{#if headshot}
			<img src={headshot} alt="" />
		{/if}
	</div>
	<div class="screenshot" style:width={`${shotWidth}px`} style:height={`${shotHeight}px`}>
		{#if screenshot}
			<img src={screenshot} alt="" />
		{/if}
	</div>
	<div class="kill">
		<FlatButton label="Kill" onclick={kill} width={65} height={34} />
	</div>
	<div class="name">{name}</div>
	{#if pidVisible}
		<div class="pid">PID: {pid}</div>
	{/if}
	<div class="enabled">
		<WinCheckBox
			label="Enabled"
			checked={enabled}
			fontSize="9pt"
			fontFamily="'Segoe UI', sans-serif"
			height={19}
			onchange={(value) => onset(pid, value)}
		/>
	</div>
</div>

<style>
	.panel {
		position: relative;
		width: 470px;
		height: 100px;
		background: var(--form-bg, #333333);
		flex: none;
	}
	.headshot {
		position: absolute;
		left: 3px;
		top: 3px;
		width: 32px;
		height: 32px;
		background: var(--panel-bg, #3d3d3d);
		overflow: hidden;
	}
	.headshot img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}
	.screenshot {
		position: absolute;
		right: 10px;
		top: 3px;
		overflow: hidden;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.screenshot img {
		width: 100%;
		height: 100%;
		object-fit: contain;
	}
	.kill {
		position: absolute;
		left: 7px;
		top: 63px;
	}
	.name {
		position: absolute;
		left: 41px;
		top: 8px;
		color: var(--label-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		white-space: nowrap;
	}
	.pid {
		position: absolute;
		left: 41px;
		top: 25px;
		color: var(--label-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		white-space: nowrap;
	}
	.enabled {
		position: absolute;
		left: 7px;
		top: 38px;
	}
</style>
