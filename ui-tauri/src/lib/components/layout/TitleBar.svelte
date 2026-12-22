<script lang="ts">
	import { getCurrentWindow } from '@tauri-apps/api/window';

	export interface CaptionSpec {
		text: string;
		right?: number;
		left?: number;
		onclick: () => void;
		aria?: string;
	}

	let {
		title,
		logo,
		logoLeft = 4,
		logoTop = 4,
		titleLeft = 33,
		titleWidth,
		buttons = [],
		height = 31,
		background = 'var(--topbar-bg)',
		titleColor = 'var(--title-fg)'
	}: {
		title: string;
		logo: string;
		logoLeft?: number;
		logoTop?: number;
		titleLeft?: number;
		titleWidth: number;
		buttons?: CaptionSpec[];
		height?: number;
		background?: string;
		titleColor?: string;
	} = $props();

	async function startDrag(event: MouseEvent) {
		if (event.button !== 0) return;
		const target = event.target as HTMLElement | null;
		if (target?.closest('[data-no-drag], .logo')) return;
		await getCurrentWindow().startDragging();
	}
</script>

<div
	class="topbar"
	style:height={`${height}px`}
	style:background
	onmousedown={startDrag}
	role="presentation"
>
	<img
		class="logo"
		src={logo}
		alt=""
		style:left={`${logoLeft}px`}
		style:top={`${logoTop}px`}
	/>
	<div class="title" style:left={`${titleLeft}px`} style:width={`${titleWidth}px`} style:color={titleColor}>
		{title}
	</div>
	{#each buttons as button (button.text + (button.right ?? button.left ?? 0))}
		<button
			class="caption"
			data-no-drag
			type="button"
			aria-label={button.aria ?? button.text}
			style:right={button.right !== undefined ? `${button.right}px` : undefined}
			style:left={button.left !== undefined ? `${button.left}px` : undefined}
			onmousedown={(event) => event.stopPropagation()}
			onclick={button.onclick}
		>
			{button.text}
		</button>
	{/each}
</div>

<style>
	.topbar {
		position: absolute;
		inset: 0 0 auto 0;
		z-index: 20;
	}
	.logo {
		position: absolute;
		width: 23px;
		height: 23px;
		object-fit: fill;
	}
	.title {
		position: absolute;
		top: 0;
		height: 31px;
		display: flex;
		align-items: center;
		justify-content: center;
		font-family: 'Segoe UI Semibold', 'Segoe UI', sans-serif;
		font-size: 9.5pt;
		font-weight: 700;
		white-space: nowrap;
		overflow: hidden;
		pointer-events: none;
	}
	.caption {
		position: absolute;
		top: 0;
		width: 20px;
		height: 23px;
		padding: 0;
		border: 0;
		background: transparent;
		color: #ffffff;
		font-family: 'Segoe UI', sans-serif;
		font-size: 8.25pt;
		line-height: 1;
		display: flex;
		align-items: center;
		justify-content: center;
		z-index: 50;
	}
	.caption:hover {
		background: var(--button-hover);
		box-shadow: inset 0 0 0 1px #808080;
	}
	.caption:active {
		background: var(--button-press);
	}
</style>
