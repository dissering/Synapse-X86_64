<script lang="ts">
	import type { EditorTab } from '../../stores/editorTabs.svelte';

	let {
		tabs,
		selectedId,
		onselect,
		onclose,
		onadd,
		oncontextmenu
	}: {
		tabs: EditorTab[];
		selectedId: number;
		onselect: (id: number) => void;
		onclose: (id: number) => void;
		onadd: () => void;
		oncontextmenu: (event: MouseEvent, id: number) => void;
	} = $props();

	// Geometry from Manina.Windows.Forms.TabControl 2.1.2 (the NuGet package
	// the WinForms build referenced): TabPadding is 4 on every side,
	// ContentSpacing is 3 and the close image is the 6x6 Xn bitmap.
	// Form1's Padding(22, 4, 22, 4) is the page-area padding; it never reached
	// the tab strip (measured against the shipped TabControl.dll).
	const TAB_PADDING = 4;
	const CONTENT_SPACING = 3;
	const CLOSE_SIZE = 8;
	const TAB_FONT = '9pt "Segoe UI", sans-serif';

	const canvas = document.createElement('canvas');
	const context = canvas.getContext('2d');

	function textWidth(text: string): number {
		if (!context) return text.length * 7;
		context.font = TAB_FONT;
		return Math.ceil(context.measureText(text).width);
	}

	// OnMeasureTab: text + ContentSpacing + CloseTabImage.Width + TabPadding.
	function tabWidth(name: string): number {
		return textWidth(name) + CONTENT_SPACING + CLOSE_SIZE + TAB_PADDING * 2;
	}
</script>

<div class="strip" role="tablist">
	{#each tabs as tab (tab.id)}
		<div
			class={tab.id === selectedId ? 'tab selected' : 'tab'}
			role="tab"
			aria-selected={tab.id === selectedId}
			tabindex="-1"
			style:width={`${tabWidth(tab.name)}px`}
			style:min-width={`${tabWidth(tab.name)}px`}
			onmousedown={(event) => {
				if (event.button === 0) onselect(tab.id);
			}}
			oncontextmenu={(event) => {
				event.preventDefault();
				onselect(tab.id);
				oncontextmenu(event, tab.id);
			}}
		>
			<span class="name">{tab.name}</span>
			<button
				type="button"
				class="close"
				aria-label={`Close ${tab.name}`}
				onmousedown={(event) => event.stopPropagation()}
				onclick={(event) => {
					event.stopPropagation();
					onclose(tab.id);
				}}
			>
				<svg viewBox="0 0 8 8" aria-hidden="true">
					<path d="M1.5 1.5 L6.5 6.5 M6.5 1.5 L1.5 6.5" />
				</svg>
			</button>
		</div>
	{/each}
	<div class="tab add" role="button" tabindex="-1" title="New tab" onmousedown={onadd}>+</div>
</div>

<style>
	.strip {
		height: 23px;
		flex: none;
		display: flex;
		align-items: stretch;
		background: var(--tab-bg);
		overflow-x: auto;
		overflow-y: hidden;
		scrollbar-width: none;
	}
	.strip::-webkit-scrollbar {
		display: none;
	}
	.tab {
		position: relative;
		height: 23px;
		display: flex;
		align-items: center;
		/* TabPadding.Left/Right; the close icon sits inside this box. */
		padding: 0 4px;
		background: var(--tab-item-bg, #6f6f6f);
		color: var(--tab-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		overflow: hidden;
		flex: none;
	}
	.tab.selected {
		background: var(--tab-item-selected, #818181);
	}
	.tab:hover:not(.add) {
		background: var(--tab-item-hover, #787878);
	}
	.tab.selected:hover {
		background: var(--tab-item-selected, #818181);
	}
	.name {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.close {
		flex: none;
		width: 8px;
		height: 8px;
		margin-left: 3px;
		padding: 0;
		border: 0;
		background: transparent;
		color: var(--tab-fg);
		opacity: 0.78;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.close svg {
		display: block;
		width: 8px;
		height: 8px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.35;
		stroke-linecap: round;
	}
	.close:hover {
		/* Never a filled square: only the glyph brightens on hover. */
		background: transparent;
		opacity: 1;
	}
	.add {
		width: 23px;
		min-width: 23px;
		padding: 0;
		justify-content: center;
		background: var(--tab-add-color);
		color: var(--tab-fg);
		font-size: 10pt;
	}
	.add:hover {
		background: rgb(77 77 77 / var(--theme-ui-alpha));
	}
</style>
