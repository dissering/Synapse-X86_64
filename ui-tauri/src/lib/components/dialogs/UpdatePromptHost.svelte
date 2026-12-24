<script lang="ts">
	import { onMount } from 'svelte';
	import { listen } from '@tauri-apps/api/event';
	import { openUrl } from '@tauri-apps/plugin-opener';
	import { update } from '../../stores/update.svelte';
	import { system } from '../../services/backend';

	interface UpdateProgressEvent {
		phase: string;
		received: number;
		total: number;
	}

	onMount(() => {
		let disposed = false;
		let unlisten: (() => void) | undefined;
		void listen<UpdateProgressEvent>('update-progress', (event) => {
			update.progress(event.payload.phase, event.payload.received, event.payload.total);
		}).then((dispose) => {
			if (disposed) dispose();
			else unlisten = dispose;
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	});

	let info = $derived(update.info);
	let phase = $derived(update.phase);
	let percent = $derived(update.percent);

	function megabytes(bytes: number): string {
		return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
	}

	async function openRelease() {
		if (info?.releaseUrl) await openUrl(info.releaseUrl);
	}

	async function restart() {
		await system.exitApp();
	}

	function keydown(event: KeyboardEvent) {
		if (event.key !== 'Escape') return;
		if (phase === 'available') {
			event.preventDefault();
			update.dismiss();
		} else if (phase === 'error') {
			event.preventDefault();
			update.closeError();
		}
	}
</script>

<svelte:window onkeydown={keydown} />

{#if info && phase !== 'idle' && phase !== 'checking'}
	<div class="overlay" role="presentation">
		<div class="panel" role="dialog" aria-modal="true" aria-label="Synapse X Update">
			<div class="titlebar">
				<span>Synapse X Update</span>
				{#if phase === 'available'}
					<button class="title-close" type="button" aria-label="Close" onclick={() => update.dismiss()}>X</button>
				{:else if phase === 'error'}
					<button class="title-close" type="button" aria-label="Close" onclick={() => update.closeError()}>X</button>
				{/if}
			</div>

			<div class="body">
				{#if phase === 'available'}
					<div class="headline">A new version of Synapse X is available.</div>
					<div class="versions">
						<div><span class="label">Installed</span><span>{info.currentVersion}</span></div>
						<div><span class="label">Latest</span><span>{info.latestVersion}</span></div>
					</div>
					{#if !info.installable}
						<div class="warning">
							This release has no verified Windows package, so it cannot be installed automatically.
							Open the release page instead.
						</div>
					{/if}
				{:else if phase === 'downloading'}
					<div class="headline">Downloading Synapse X {info.latestVersion}...</div>
					<div class="track"><div class="fill" style:width={`${percent}%`}></div></div>
					<div class="status">
						<span>{megabytes(update.received)} / {update.total > 0 ? megabytes(update.total) : '?'}</span>
						<span>{percent}%</span>
					</div>
				{:else if phase === 'verifying'}
					<div class="headline">Verifying the download...</div>
					<div class="track"><div class="fill" style:width="100%"></div></div>
					<div class="status"><span>Checking the SHA-256 digest</span><span>100%</span></div>
				{:else if phase === 'applying'}
					<div class="headline">Preparing to install...</div>
					<div class="track"><div class="fill" style:width="100%"></div></div>
					<div class="status"><span>The update helper is waiting for Synapse X to close.</span></div>
				{:else if phase === 'ready'}
					<div class="headline">The update has been downloaded and verified.</div>
					<div class="note">Close Synapse X now so the helper can replace it. It will restart automatically.</div>
				{:else if phase === 'error'}
					<div class="headline">The update could not be installed.</div>
					<div class="error-text">{update.error}</div>
					{#if info.releaseUrl}
						<div class="note">You can install it manually from the release page.</div>
					{/if}
				{/if}
			</div>

			<div class="buttons">
				{#if phase === 'available'}
					{#if info.installable}
						<button type="button" onclick={() => void update.install()}>Update now</button>
					{/if}
					{#if info.releaseUrl}
						<button type="button" onclick={() => void openRelease()}>Release page</button>
					{/if}
					<button type="button" onclick={() => update.dismiss()}>Later</button>
				{:else if phase === 'downloading'}
					<button type="button" onclick={() => void update.cancel()}>Cancel</button>
				{:else if phase === 'ready'}
					<button type="button" onclick={() => void restart()}>Close now</button>
				{:else if phase === 'error'}
					{#if info.releaseUrl}
						<button type="button" onclick={() => void openRelease()}>Release page</button>
					{/if}
					<button type="button" onclick={() => update.closeError()}>Close</button>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	.overlay {
		position: fixed;
		inset: 0;
		z-index: 320;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.panel {
		width: 430px;
		background: var(--form-bg, #333333);
		color: var(--label-fg, #ffffff);
		border: 1px solid #1e1e1e;
		box-shadow: 0 8px 26px rgba(0, 0, 0, 0.6);
		font-family: 'Segoe UI', Tahoma, sans-serif;
		font-size: 9pt;
	}
	.titlebar {
		height: 30px;
		display: flex;
		align-items: center;
		padding: 0 4px 0 10px;
		background: var(--topbar-bg, #3d3d3d);
		border-bottom: 1px solid #1e1e1e;
	}
	.titlebar span {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.title-close {
		margin-left: auto;
		width: 24px;
		height: 22px;
		border: 0;
		background: transparent;
		color: inherit;
		font-family: inherit;
		font-size: 9pt;
	}
	.title-close:hover {
		background: rgb(232 17 35 / var(--theme-ui-alpha));
		color: #ffffff;
	}
	.body {
		padding: 18px 20px 10px 20px;
	}
	.headline {
		font-weight: 600;
		margin-bottom: 12px;
	}
	.versions {
		display: grid;
		gap: 4px;
		margin-bottom: 10px;
	}
	.versions div {
		display: flex;
		gap: 10px;
	}
	.label {
		width: 64px;
		color: #a8a8a8;
	}
	.warning,
	.note {
		color: #c9c9c9;
		line-height: 1.4;
	}
	.warning {
		color: #f5c76b;
	}
	.track {
		height: 14px;
		background: var(--main-panel-bg, #1e1e1e);
		border: 1px solid #141414;
		overflow: hidden;
	}
	.fill {
		height: 100%;
		background: linear-gradient(180deg, #4f7fae, #2c3e4e);
		transition: width 120ms linear;
	}
	.status {
		display: flex;
		justify-content: space-between;
		margin-top: 6px;
		color: #a8a8a8;
	}
	.error-text {
		white-space: pre-wrap;
		word-break: break-word;
		line-height: 1.4;
		margin-bottom: 10px;
		color: #ff8a8a;
	}
	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		padding: 6px 16px 14px 16px;
	}
	.buttons button {
		min-width: 84px;
		height: 25px;
		padding: 0 10px;
		background: var(--button-bg, #3d3d3d);
		color: var(--button-fg, #ffffff);
		border: 1px solid #1e1e1e;
		font-family: inherit;
		font-size: 9pt;
	}
	.buttons button:hover {
		background: var(--button-hover, #2c3e4e);
	}
	.buttons button:active {
		background: var(--button-press, #364858);
	}
</style>
