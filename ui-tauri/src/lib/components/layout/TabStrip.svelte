<script lang="ts">
	import Xn from '../../../assets/Xn.png';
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
	const CLOSE_SIZE = 6;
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
				<img src={Xn} alt="" />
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
		/* TabPadding.Left/Right; the close image sits inside this box. */
		padding: 0 4px;
		background: #6f6f6f;
		color: var(--tab-fg);
		font-family: 'Segoe UI', sans-serif;
		font-size: 9pt;
		overflow: hidden;
		flex: none;
	}
	.tab.selected {
		background: #818181;
	}
	.tab:hover:not(.add) {
		background: #787878;
	}
	.tab.selected:hover {
		background: #818181;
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
		width: 6px;
		height: 6px;
		margin-left: 3px;
		padding: 0;
		border: 0;
		background: transparent;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.close img {
		display: block;
		width: 6px;
		height: 6px;
	}
	.close:hover {
		/* Manina's HotTabBackColor, used for the close button hot state. */
		background: #ebebeb;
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
		background: #4d4d4d;
	}
</style>
