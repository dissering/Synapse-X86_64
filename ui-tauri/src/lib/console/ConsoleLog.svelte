<script lang="ts">
	import { consoleLog } from '../stores/console.svelte';
	import { rowsFor, type LogRow } from '../console/format';
	import { INFO_ICON, WARNING_ICON, ERROR_ICON } from '../console/icons';

	let scroller: HTMLDivElement;
	let rows = $derived.by(() => consoleLog.entries.flatMap((entry) => rowsFor(entry)));

	const COLORS = {
		output: 'var(--console-text, #ebebeb)',
		warning: 'var(--console-warning, #f5c76b)',
		error: 'var(--console-error, #ff6b6b)'
	};

	function icon(row: LogRow): string {
		if (row.kind === 'warning') return WARNING_ICON;
		if (row.kind === 'error') return ERROR_ICON;
		return INFO_ICON;
	}

	function color(row: LogRow): string {
		if (row.trace) return 'var(--console-trace, #d47a7a)';
		return COLORS[row.kind];
	}

	$effect(() => {
		// Rebuild on every append, then pin to the bottom like ScrollToBottom.
		consoleLog.revision;
		if (scroller) scroller.scrollTop = scroller.scrollHeight;
	});

	function wheel(event: WheelEvent) {
		event.preventDefault();
		if (!scroller) return;
		// Three 17px rows per notch, matching OnMouseWheel.
		scroller.scrollTop -= Math.sign(event.deltaY) * 3 * 17;
	}
</script>

<div class="log dark-scroll" bind:this={scroller} onwheel={wheel} role="log" aria-live="polite">
	<div class="content">
		{#each rows as row, index (index)}
			<div class="row">
				<span class="icon-cell">
					{#if row.icon}
						<span
							class="icon"
							style:--icon-url={`url("${icon(row)}")`}
							style:background-color={color(row)}
						></span>
					{/if}
				</span>
				<span
					class={row.trace ? 'text trace' : row.bold ? 'text bold' : 'text'}
					style:padding-left={`${row.indent}ch`}
					style:color={color(row)}
				>
					{#if row.stamp}<span class="stamp">{row.stamp} -- </span>{/if}{row.text}
				</span>
			</div>
		{/each}
	</div>
</div>

<style>
	.log {
		position: absolute;
		inset: 0;
		overflow-y: scroll;
		overflow-x: hidden;
		background: transparent;
		padding: 10px 0;
	}
	.content {
		min-height: 100%;
	}
	.row {
		display: grid;
		grid-template-columns: 15px 1fr;
		column-gap: 9px;
		padding: 0 10px 0 12px;
		align-items: start;
	}
	.icon-cell {
		width: 15px;
		height: 17px;
		display: flex;
		align-items: center;
	}
	.icon {
		width: 15px;
		height: 15px;
		display: block;
		-webkit-mask-image: var(--icon-url);
		mask-image: var(--icon-url);
		-webkit-mask-size: contain;
		mask-size: contain;
		-webkit-mask-repeat: no-repeat;
		mask-repeat: no-repeat;
		-webkit-mask-position: center;
		mask-position: center;
	}
	.text {
		font-family: Consolas, 'Courier New', monospace;
		font-size: 9pt;
		line-height: 17px;
		white-space: pre-wrap;
		word-break: break-all;
		min-width: 0;
	}
	.text.bold {
		font-weight: 700;
	}
	.stamp {
		color: var(--console-stamp, #929292);
	}
</style>
