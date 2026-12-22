<script lang="ts">
	let {
		label,
		onclick,
		disabled = false,
		width,
		height = 35,
		fontSize = '11pt',
		fontFamily = "'Segoe UI', sans-serif"
	}: {
		label: string;
		onclick: () => void;
		disabled?: boolean;
		width?: number | string;
		height?: number;
		fontSize?: string;
		fontFamily?: string;
	} = $props();
</script>

<button
	type="button"
	class="flat"
	{disabled}
	style:width={typeof width === 'number' ? `${width}px` : width}
	style:height={`${height}px`}
	style:font-size={fontSize}
	style:font-family={fontFamily}
	onclick={onclick}
>
	{label}
</button>

<style>
	.flat {
		background: var(--button-bg);
		color: var(--button-fg);
		border: 0;
		padding: 0;
		display: flex;
		align-items: center;
		justify-content: center;
		overflow: hidden;
		white-space: nowrap;
	}
	.flat:hover:not(:disabled) {
		background: var(--button-hover);
		box-shadow: inset 0 0 0 1px #808080;
	}
	.flat:active:not(:disabled) {
		background: var(--button-press);
	}
	.flat:disabled {
		color: #808080;
	}
</style>
