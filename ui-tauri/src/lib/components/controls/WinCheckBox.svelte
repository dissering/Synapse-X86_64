<script lang="ts">
	let {
		checked = false,
		label,
		onchange,
		fontSize = '12pt',
		fontFamily = 'Calibri, sans-serif',
		width,
		height = 23
	}: {
		checked?: boolean;
		label: string;
		onchange?: (checked: boolean) => void;
		fontSize?: string;
		fontFamily?: string;
		width?: number;
		height?: number;
	} = $props();
</script>

<div
	class="check"
	role="checkbox"
	aria-checked={checked}
	tabindex="0"
	style:width={width !== undefined ? `${width}px` : undefined}
	style:height={`${height}px`}
	style:font-size={fontSize}
	style:font-family={fontFamily}
	style:color="var(--checkbox-fg)"
	onclick={() => onchange?.(!checked)}
	onkeydown={(event) => {
		if (event.key === ' ' || event.key === 'Enter') {
			event.preventDefault();
			onchange?.(!checked);
		}
	}}
>
	<span class={checked ? 'box on' : 'box'} aria-hidden="true"></span>
	<span class="text">{label}</span>
</div>

<style>
	.check {
		position: relative;
		display: inline-flex;
		align-items: center;
		white-space: nowrap;
		outline: none;
	}
	.box {
		flex: none;
		width: 13px;
		height: 13px;
		background: rgb(240 240 240 / var(--theme-ui-alpha));
		border: 1px solid #8a8a8a;
		position: relative;
	}
	.check:hover .box {
		border-color: #5c5c5c;
	}
	.box.on::after {
		content: '';
		position: absolute;
		left: 3px;
		top: 0px;
		width: 4px;
		height: 8px;
		border-right: 2px solid #000000;
		border-bottom: 2px solid #000000;
		transform: rotate(45deg);
	}
	.text {
		margin-left: 2px;
		white-space: pre;
		overflow: hidden;
	}
	.check:focus-visible {
		outline: 1px dotted #ffffff;
		outline-offset: 1px;
	}
</style>
