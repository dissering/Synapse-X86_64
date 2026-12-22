<script lang="ts">
	import { onMount } from 'svelte';

	let {
		items,
		value = '',
		onchange,
		width = 273,
		height = 24,
		fontSize = '9pt'
	}: {
		items: string[];
		value?: string;
		onchange?: (value: string) => void;
		width?: number;
		height?: number;
		fontSize?: string;
	} = $props();

	let open = $state(false);
	let up = $state(false);
	let root: HTMLDivElement;
	let highlight = $state(-1);

	function choose(index: number) {
		if (index < 0 || index >= items.length) return;
		open = false;
		onchange?.(items[index]);
	}

	function toggle() {
		if (!open && root) {
			const bounds = root.getBoundingClientRect();
			up = window.innerHeight - bounds.bottom < 200;
		}
		open = !open;
		highlight = Math.max(0, items.indexOf(value));
	}

	function keydown(event: KeyboardEvent) {
		if (!open) {
			if (event.key === 'Enter' || event.key === ' ' || event.key === 'ArrowDown') {
				event.preventDefault();
				toggle();
			} else if (event.key === 'ArrowUp' || event.key === 'ArrowDown') {
				const index = items.indexOf(value);
				choose(Math.max(0, Math.min(items.length - 1, index + (event.key === 'ArrowUp' ? -1 : 1))));
			}
			return;
		}
		if (event.key === 'Escape') {
			open = false;
		} else if (event.key === 'ArrowDown') {
			event.preventDefault();
			highlight = Math.min(items.length - 1, highlight + 1);
		} else if (event.key === 'ArrowUp') {
			event.preventDefault();
			highlight = Math.max(0, highlight - 1);
		} else if (event.key === 'Enter') {
			event.preventDefault();
			choose(highlight);
		}
	}

	onMount(() => {
		function outside(event: MouseEvent) {
			if (root && !root.contains(event.target as Node)) open = false;
		}
		document.addEventListener('mousedown', outside);
		return () => document.removeEventListener('mousedown', outside);
	});
</script>

<div class="combo" bind:this={root} style:width={`${width}px`} style:height={`${height}px`} role="presentation">
	<button
		type="button"
		class="face"
		style:font-size={fontSize}
		onclick={toggle}
		onkeydown={keydown}
	>
		<span class="value">{value}</span>
		<span class="arrow" aria-hidden="true"></span>
	</button>
	{#if open}
		<div class={up ? 'dropdown up' : 'dropdown'} style:width={`${width}px`} role="listbox" tabindex="-1">
			{#each items as item, index (item)}
				<div
					class={index === highlight ? 'option highlighted' : 'option'}
					role="option"
					aria-selected={index === highlight}
					tabindex="-1"
					onmouseenter={() => (highlight = index)}
					onmousedown={(event) => {
						event.preventDefault();
						choose(index);
					}}
				>
					{item}
				</div>
			{/each}
		</div>
	{/if}
</div>

<style>
	.combo {
		position: relative;
	}
	.face {
		width: 100%;
		height: 100%;
		border: 0;
		background: var(--combo-bg);
		color: var(--combo-fg);
		display: flex;
		align-items: center;
		padding: 0 20px 0 3px;
		text-align: left;
	}
	.value {
		flex: 1;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.arrow {
		position: absolute;
		right: 6px;
		top: 50%;
		margin-top: -2px;
		width: 0;
		height: 0;
		border-left: 4px solid transparent;
		border-right: 4px solid transparent;
		border-top: 5px solid #cfcfcf;
	}
	.dropdown {
		position: absolute;
		left: 0;
		top: 100%;
		z-index: 80;
		max-height: 280px;
		overflow-y: auto;
		background: var(--combo-bg);
		border: 1px solid #808080;
	}
	.dropdown.up {
		top: auto;
		bottom: 100%;
	}
	.option {
		height: 20px;
		line-height: 20px;
		padding: 0 4px;
		color: var(--combo-fg);
		font-size: 9pt;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.option.highlighted {
		background: var(--button-hover);
		outline: 1px solid #808080;
		outline-offset: -1px;
	}
</style>
