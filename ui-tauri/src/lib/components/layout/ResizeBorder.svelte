<script lang="ts">
	import { getCurrentWindow } from '@tauri-apps/api/window';

	type Direction =
		| 'East'
		| 'North'
		| 'NorthEast'
		| 'NorthWest'
		| 'South'
		| 'SouthEast'
		| 'SouthWest'
		| 'West';

	let { width = 10 }: { width?: number } = $props();

	async function begin(event: MouseEvent, direction: Direction) {
		if (event.button !== 0) return;
		event.preventDefault();
		const current = getCurrentWindow();
		if (await current.isMaximized()) return;
		await current.startResizeDragging(direction);
	}

	const edges: { name: string; direction: Direction; cursor: string }[] = [
		{ name: 'top', direction: 'North', cursor: 'ns-resize' },
		{ name: 'bottom', direction: 'South', cursor: 'ns-resize' },
		{ name: 'left', direction: 'West', cursor: 'ew-resize' },
		{ name: 'right', direction: 'East', cursor: 'ew-resize' }
	];
	const corners: { name: string; direction: Direction; cursor: string }[] = [
		{ name: 'top-left', direction: 'NorthWest', cursor: 'nwse-resize' },
		{ name: 'top-right', direction: 'NorthEast', cursor: 'nesw-resize' },
		{ name: 'bottom-left', direction: 'SouthWest', cursor: 'nesw-resize' },
		{ name: 'bottom-right', direction: 'SouthEast', cursor: 'nwse-resize' }
	];
</script>

{#each edges as edge (edge.name)}
	<div
		class="edge {edge.name}"
		style:--edge={`${width}px`}
		style:cursor={edge.cursor}
		onmousedown={(event) => begin(event, edge.direction)}
		role="presentation"
	></div>
{/each}
{#each corners as corner (corner.name)}
	<div
		class="corner {corner.name}"
		style:--edge={`${width}px`}
		style:cursor={corner.cursor}
		onmousedown={(event) => begin(event, corner.direction)}
		role="presentation"
	></div>
{/each}

<style>
	.edge,
	.corner {
		position: fixed;
		z-index: 40;
	}
	.edge.top {
		top: 0;
		left: var(--edge);
		right: var(--edge);
		height: var(--edge);
	}
	.edge.bottom {
		bottom: 0;
		left: var(--edge);
		right: var(--edge);
		height: var(--edge);
	}
	.edge.left {
		left: 0;
		top: var(--edge);
		bottom: var(--edge);
		width: var(--edge);
	}
	.edge.right {
		right: 0;
		top: var(--edge);
		bottom: var(--edge);
		width: var(--edge);
	}
	.corner {
		width: var(--edge);
		height: var(--edge);
	}
	.corner.top-left {
		top: 0;
		left: 0;
	}
	.corner.top-right {
		top: 0;
		right: 0;
	}
	.corner.bottom-left {
		bottom: 0;
		left: 0;
	}
	.corner.bottom-right {
		bottom: 0;
		right: 0;
	}
</style>
