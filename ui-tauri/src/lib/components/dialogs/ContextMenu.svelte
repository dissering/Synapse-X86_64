<script lang="ts">
	import { onMount } from 'svelte';

	export interface MenuItem {
		label?: string;
		separator?: boolean;
		disabled?: boolean;
		action?: () => void;
	}

	let {
		x,
		y,
		items,
		onclose
	}: {
		x: number;
		y: number;
		items: MenuItem[];
		onclose: () => void;
	} = $props();

	let menu: HTMLDivElement;

	onMount(() => {
		function pointer(event: MouseEvent) {
			if (menu && !menu.contains(event.target as Node)) onclose();
		}
		function key(event: KeyboardEvent) {
			if (event.key === 'Escape') onclose();
		}
		document.addEventListener('mousedown', pointer, true);
		document.addEventListener('keydown', key);
		return () => {
			document.removeEventListener('mousedown', pointer, true);
			document.removeEventListener('keydown', key);
		};
	});

	function run(item: MenuItem) {
		if (item.disabled || !item.action) return;
		onclose();
		item.action();
	}
</script>

<div
	class="menu"
	bind:this={menu}
	role="menu"
	tabindex="-1"
	style:left={`${x}px`}
	style:top={`${y}px`}
	oncontextmenu={(event) => event.preventDefault()}
>
	{#each items as item, index (index)}
		{#if item.separator}
			<div class="separator" role="separator"></div>
		{:else}
			<div
				class={item.disabled ? 'entry disabled' : 'entry'}
				role="menuitem"
				aria-disabled={item.disabled}
				tabindex="-1"
				onmousedown={(event) => {
					event.preventDefault();
					event.stopPropagation();
					run(item);
				}}
				onkeydown={(event) => {
					if (event.key === 'Enter') run(item);
				}}
			>
				{item.label}
			</div>
		{/if}
	{/each}
</div>

<style>
	.menu {
		position: fixed;
		z-index: 200;
		min-width: 160px;
		padding: 2px 0;
		background: rgb(240 240 240 / var(--theme-ui-alpha));
		border: 1px solid #a0a0a0;
		box-shadow: 1px 1px 2px rgba(0, 0, 0, 0.35);
		color: #000000;
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		outline: none;
	}
	.entry {
		height: 22px;
		display: flex;
		align-items: center;
		padding: 0 24px 0 28px;
		white-space: nowrap;
	}
	.entry:hover:not(.disabled) {
		background: rgb(204 232 255 / var(--theme-ui-alpha));
		box-shadow: inset 0 0 0 1px #99c9ef;
	}
	.entry.disabled {
		color: #9a9a9a;
	}
	.separator {
		height: 1px;
		margin: 3px 0;
		background: rgb(208 208 208 / var(--theme-ui-alpha));
	}
</style>
