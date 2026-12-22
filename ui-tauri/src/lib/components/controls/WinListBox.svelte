<script lang="ts">
	let {
		items,
		selectedIndex = $bindable(-1),
		itemHeight = 15,
		fontSize = '9pt',
		background = 'var(--list-bg)',
		color = 'var(--list-fg)',
		onselect,
		onactivate,
		oncontextmenu
	}: {
		items: string[];
		selectedIndex?: number;
		itemHeight?: number;
		fontSize?: string;
		background?: string;
		color?: string;
		onselect?: (index: number, item: string) => void;
		onactivate?: (index: number, item: string) => void;
		oncontextmenu?: (event: MouseEvent, index: number) => void;
	} = $props();

	let root: HTMLDivElement;

	function select(index: number) {
		selectedIndex = index;
		onselect?.(index, items[index]);
	}

	function itemMouseDown(event: MouseEvent, index: number) {
		if (event.button !== 0) return;
		root?.focus();
		select(index);
	}

	function itemDoubleClick(index: number) {
		onactivate?.(index, items[index]);
	}

	function itemContextMenu(event: MouseEvent, index: number) {
		event.preventDefault();
		event.stopPropagation();
		root?.focus();
		select(index);
		oncontextmenu?.(event, index);
	}

	function emptyContextMenu(event: MouseEvent) {
		event.preventDefault();
		selectedIndex = -1;
		oncontextmenu?.(event, -1);
	}

	function keydown(event: KeyboardEvent) {
		if (!items.length) return;
		const page = Math.max(1, Math.floor((root?.clientHeight ?? itemHeight) / itemHeight) - 1);
		let next = selectedIndex;
		switch (event.key) {
			case 'ArrowDown':
				next = Math.min(items.length - 1, selectedIndex + 1);
				break;
			case 'ArrowUp':
				next = Math.max(0, selectedIndex - 1);
				break;
			case 'PageDown':
				next = Math.min(items.length - 1, selectedIndex + page);
				break;
			case 'PageUp':
				next = Math.max(0, selectedIndex - page);
				break;
			case 'Home':
				next = 0;
				break;
			case 'End':
				next = items.length - 1;
				break;
			case 'Enter':
				if (selectedIndex >= 0) onactivate?.(selectedIndex, items[selectedIndex]);
				return;
			default:
				return;
		}
		event.preventDefault();
		if (next < 0) next = 0;
		select(next);
		const element = root?.querySelector<HTMLElement>(`[data-index="${next}"]`);
		element?.scrollIntoView({ block: 'nearest' });
	}
</script>

<div
	class="list dark-scroll"
	bind:this={root}
	role="listbox"
	tabindex="0"
	style:background
	style:color
	style:font-size={fontSize}
	onkeydown={keydown}
	oncontextmenu={emptyContextMenu}
>
	{#each items as item, index (item + index)}
		<div
			class={index === selectedIndex ? 'item selected' : 'item'}
			data-index={index}
			role="option"
			tabindex="-1"
			aria-selected={index === selectedIndex}
			style:height={`${itemHeight}px`}
			style:line-height={`${itemHeight}px`}
			onmousedown={(event) => itemMouseDown(event, index)}
			ondblclick={() => itemDoubleClick(index)}
			oncontextmenu={(event) => itemContextMenu(event, index)}
		>
			{item}
		</div>
	{/each}
</div>

<style>
	.list {
		overflow-y: auto;
		overflow-x: hidden;
		outline: none;
		border: 0;
		padding: 0;
	}
	.item {
		padding-left: 2px;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.item.selected {
		background: var(--button-press);
		box-shadow: inset 0 0 0 1px #808080;
	}
	.list:focus .item.selected {
		outline: 1px dotted #ffffff;
		outline-offset: -2px;
	}
</style>
