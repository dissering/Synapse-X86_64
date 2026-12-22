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

	const canvas = document.createElement('canvas');
	const context = canvas.getContext('2d');

	// Manina measures with GDI. The browser measurement is close but not
	// identical; the report calls this out as unverified.
	function tabWidth(name: string): number {
		if (!context) return name.length * 7 + 44;
		context.font = '12px "Segoe UI"';
		return Math.ceil(context.measureText(name).width) + 44;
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
		padding-left: 22px;
		padding-right: 4px;
		max-width: calc(100% - 44px);
		overflow: hidden;
		white-space: nowrap;
		text-overflow: ellipsis;
	}
	.close {
		position: absolute;
		right: 4px;
		top: 3px;
		width: 17px;
		height: 17px;
		padding: 0;
		border: 0;
		background: transparent;
		display: flex;
		align-items: center;
		justify-content: center;
	}
	.close img {
		width: 16px;
		height: 16px;
		object-fit: contain;
	}
	.close:hover {
		background: #9a9a9a;
	}
	.add {
		width: 23px;
		justify-content: center;
		align-items: center;
		display: flex;
		background: var(--tab-add-color);
		color: var(--tab-fg);
		font-size: 10pt;
	}
	.add:hover {
		background: #4d4d4d;
	}
</style>
