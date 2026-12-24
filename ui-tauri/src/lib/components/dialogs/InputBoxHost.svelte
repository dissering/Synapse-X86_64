<script lang="ts">
	import { tick } from 'svelte';
	import { dialogs } from '../../stores/dialogs.svelte';

	let box = $derived(dialogs.inputBox);
	let value = $state('');
	let input = $state<HTMLInputElement>();

	$effect(() => {
		if (box) {
			value = box.value;
			tick().then(() => {
				input?.focus();
				input?.select();
			});
		}
	});

	function submit() {
		dialogs.submitInput(value);
	}

	function keydown(event: KeyboardEvent) {
		if (!box) return;
		if (event.key === 'Enter') {
			event.preventDefault();
			submit();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			dialogs.submitInput(null);
		}
	}
</script>

<svelte:window onkeydown={keydown} />

{#if box}
	<div class="overlay" role="presentation">
		<div class="inputbox" role="dialog" aria-modal="true" aria-label={box.title}>
			<div class="titlebar">
				<span>{box.title}</span>
				<button class="title-close" type="button" aria-label="Close" onclick={() => dialogs.submitInput(null)}>X</button>
			</div>
			<div class="body">
				<label class="prompt" for="vb-input">{box.prompt}</label>
				<input id="vb-input" bind:this={input} bind:value class="field" />
			</div>
			<div class="buttons">
				<button type="button" onclick={submit}>OK</button>
				<button type="button" onclick={() => dialogs.submitInput(null)}>Cancel</button>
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
	.inputbox {
		width: 380px;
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
		border-bottom: 1px solid #e2e2e2;
	}
	.title-close {
		margin-left: auto;
		width: 24px;
		height: 22px;
		border: 0;
		background: transparent;
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
	}
	.title-close:hover {
		background: rgb(232 17 35 / var(--theme-ui-alpha));
		color: #ffffff;
	}
	.body {
		padding: 16px 16px 8px 16px;
		display: flex;
		flex-direction: column;
		gap: 8px;
	}
	.prompt {
		min-height: 18px;
	}
	.field {
		height: 23px;
		border: 1px solid #7a7a7a;
		background: rgb(255 255 255 / var(--theme-ui-alpha));
		color: #000000;
		padding: 0 4px;
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		outline: none;
	}
	.field:focus {
		border-color: #0078d7;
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
	}
	.buttons button:hover {
		background: rgb(229 241 251 / var(--theme-ui-alpha));
		border-color: #0078d7;
	}
</style>
