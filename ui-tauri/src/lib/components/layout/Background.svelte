<script lang="ts">
	import { onMount } from 'svelte';
	import { theme, backgroundKind, schemeOf } from '../../stores/theme.svelte';
	import { settings } from '../../stores/settings.svelte';
	import { themeMediaService } from '../../services/theme';

	let source = $state<string | null>(null);

	const path = $derived(theme.user.backgroundPath);
	const kind = $derived(backgroundKind(path));
	const opacity = $derived(theme.user.backgroundOpacity / 100);
	const dimColor = $derived(theme.user.dimColor);
	const dimOpacity = $derived(theme.user.dimOpacity / 100);

	// The muted attribute alone does not always set the property autoplay
	// policy checks, so force it before the element starts playing.
	function mute(node: HTMLVideoElement) {
		node.muted = true;
	}

	function mimeFor(value: string): string {
		switch ((value.split('.').pop() ?? '').toLowerCase()) {
			case 'png':
				return 'image/png';
			case 'jpg':
			case 'jpeg':
				return 'image/jpeg';
			case 'webp':
				return 'image/webp';
			case 'mp4':
				return 'video/mp4';
			case 'webm':
				return 'video/webm';
			default:
				return 'application/octet-stream';
		}
	}

	// The user theme reaches :root once per window; panels read the variables.
	$effect(() => {
		theme.apply();
	});

	$effect(() => {
		const current = path;
		source = null;
		if (!current) return;
		const scheme = schemeOf(current);
		if (scheme) {
			// Remote media is only ever loaded over https.
			if (scheme === 'https') source = current;
			return;
		}
		let cancelled = false;
		let url: string | null = null;
		void themeMediaService
			.load(current)
			.then((bytes) => {
				if (cancelled) return;
				url = URL.createObjectURL(new Blob([bytes], { type: mimeFor(current) }));
				source = url;
			})
			.catch(() => {
				// A missing or refused file just leaves the solid theme.
				if (!cancelled) source = null;
			});
		return () => {
			cancelled = true;
			if (url) URL.revokeObjectURL(url);
		};
	});

	onMount(() => {
		if (!settings.loaded) void settings.load();
		let disposed = false;
		let unlisten: (() => void) | undefined;
		void settings.listenForChanges().then((off) => {
			if (disposed) off();
			else unlisten = off;
		});
		return () => {
			disposed = true;
			unlisten?.();
		};
	});
</script>

<div class="theme-layer" aria-hidden="true">
	{#if source && kind !== 'none'}
		<div class="media" style:opacity={String(opacity)}>
			{#if kind === 'video'}
				<video {@attach mute} src={source} autoplay muted loop playsinline preload="auto"></video>
			{:else}
				<img src={source} alt="" />
			{/if}
		</div>
	{/if}
	<div class="dim" style:background-color={dimColor} style:opacity={String(dimOpacity)}></div>
</div>

<style>
	.theme-layer {
		position: fixed;
		inset: 0;
		/* Below every in-flow surface, above the window background: the
		   translucent panels tint it instead of hiding it. */
		z-index: -1;
		overflow: hidden;
		pointer-events: none;
	}
	.media,
	.dim {
		position: absolute;
		inset: 0;
	}
	.media img,
	.media video {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
</style>
