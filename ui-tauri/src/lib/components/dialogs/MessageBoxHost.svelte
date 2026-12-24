<script lang="ts">
	import { dialogs } from '../../stores/dialogs.svelte';

	let box = $derived(dialogs.messageBox);

	function answer(value: boolean) {
		dialogs.answer(value);
	}

	function keydown(event: KeyboardEvent) {
		if (!box) return;
		if (event.key === 'Escape') {
			event.preventDefault();
			answer(false);
		} else if (event.key === 'Enter') {
			event.preventDefault();
			answer(true);
		}
	}
</script>

<svelte:window onkeydown={keydown} />

{#if box}
	<div class="overlay" role="presentation">
		<div class="msgbox" role="dialog" aria-modal="true" aria-label={box.title}>
			<div class="titlebar">
				<span>{box.title}</span>
				<button class="title-close" type="button" aria-label="Close" onclick={() => answer(false)}>X</button>
			</div>
			<div class="body">
				{#if box.icon !== 'none'}
				<div class={box.icon === 'warning' ? 'icon warning' : box.icon === 'error' ? 'icon error' : box.icon === 'question' ? 'icon question' : 'icon info'}>
					{#if box.icon === 'warning'}
						<svg viewBox="0 0 32 32" aria-hidden="true">
							<path d="M16 2 L31 29 H1 Z" fill="#ffcc00" stroke="#d4a900" />
							<rect x="14.5" y="10" width="3" height="11" fill="#000" />
							<rect x="14.5" y="23" width="3" height="3" fill="#000" />
						</svg>
					{:else if box.icon === 'error'}
						<svg viewBox="0 0 32 32" aria-hidden="true">
							<circle cx="16" cy="16" r="14" fill="#d13438" stroke="#a4262c" />
							<path d="M10 10 L22 22 M22 10 L10 22" stroke="#fff" stroke-width="3" stroke-linecap="round" />
						</svg>
					{:else if box.icon === 'question'}
						<svg viewBox="0 0 32 32" aria-hidden="true">
							<circle cx="16" cy="16" r="14" fill="#0078d7" stroke="#005a9e" />
							<text x="16" y="23" text-anchor="middle" font-size="19" font-weight="bold" fill="#fff">?</text>
						</svg>
					{:else}
						<svg viewBox="0 0 32 32" aria-hidden="true">
							<circle cx="16" cy="16" r="14" fill="#0078d7" stroke="#005a9e" />
							<rect x="14.5" y="12" width="3" height="12" fill="#fff" />
							<circle cx="16" cy="8" r="2" fill="#fff" />
						</svg>
					{/if}
				</div>
				{/if}
				<div class="message">{box.message}</div>
			</div>
			<div class="buttons">
				{#if box.buttons === 'yesno'}
					<button type="button" onclick={() => answer(true)}>Yes</button>
					<button type="button" onclick={() => answer(false)}>No</button>
				{:else}
					<button type="button" onclick={() => answer(true)}>OK</button>
				{/if}
			</div>
		</div>
	</div>
{/if}

<style>
	.overlay {
		position: fixed;
		inset: 0;
		z-index: 300;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.msgbox {
		min-width: 370px;
		max-width: 530px;
		background: rgb(240 240 240 / var(--theme-ui-alpha));
		color: #000000;
		border: 1px solid #8c8c8c;
		box-shadow: 2px 2px 6px rgba(0, 0, 0, 0.4);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
	}
	.titlebar {
		height: 30px;
		display: flex;
		align-items: center;
		padding: 0 4px 0 10px;
		background: rgb(240 240 240 / var(--theme-ui-alpha));
		border-bottom: 1px solid #e2e2e2;
	}
	.title-close {
		margin-left: auto;
		width: 24px;
		height: 22px;
		border: 0;
		background: transparent;
		color: #000000;
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
	}
	.title-close:hover {
		background: rgb(232 17 35 / var(--theme-ui-alpha));
		color: #ffffff;
	}
	.body {
		display: flex;
		gap: 16px;
		padding: 20px 20px 10px 20px;
	}
	.icon {
		width: 32px;
		height: 32px;
		flex: none;
	}
	.icon svg {
		width: 32px;
		height: 32px;
		display: block;
	}
	.message {
		white-space: pre-wrap;
		line-height: 1.4;
		word-break: break-word;
		padding-top: 2px;
	}
	.buttons {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		padding: 8px 16px 14px 16px;
	}
	.buttons button {
		min-width: 75px;
		height: 23px;
		background: rgb(225 225 225 / var(--theme-ui-alpha));
		border: 1px solid #adadad;
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		color: #000000;
	}
	.buttons button:hover {
		background: rgb(229 241 251 / var(--theme-ui-alpha));
		border-color: #0078d7;
	}
	.buttons button:active {
		background: rgb(204 228 247 / var(--theme-ui-alpha));
	}
</style>
