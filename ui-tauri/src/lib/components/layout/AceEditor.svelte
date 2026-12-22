<script lang="ts">
	import type { AceApi } from '../../../types/editor';

	let {
		initialContent = '',
		themeName = 'synapse',
		customHtml = null,
		onregister
	}: {
		initialContent?: string;
		themeName?: string;
		customHtml?: string | null;
		onregister?: (api: AceApi) => void;
	} = $props();

	let frame = $state<HTMLIFrameElement>();
	let documentHtml = $state<string | null>(null);
	let customFailed = $state(false);

	const scriptSources: [string, string][] = [
		['ace.js', '/editor/ace.js'],
		['ext-language_tools.js', '/editor/ext-language_tools.js'],
		['mode-lua.js', '/editor/mode-lua.js']
	];

	let cachedHtml: string | null = null;
	let cachedDocument: Promise<string> | null = null;

	function base64Utf8(text: string): string {
		const bytes = new TextEncoder().encode(text);
		let binary = '';
		const chunk = 0x8000;
		for (let index = 0; index < bytes.length; index += chunk) {
			binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
		}
		return btoa(binary);
	}

	/** Mirrors EmbedJavaScriptContent: the three editor scripts are inlined. */
	async function buildCustomDocument(html: string): Promise<string> {
		let result = html;
		for (const [name, url] of scriptSources) {
			const source = await fetch(url).then((response) => response.text());
			const dataUrl = `data:text/javascript;base64,${base64Utf8(source)}`;
			result = result.split(`src="${name}"`).join(`src="${dataUrl}"`);
		}
		return result;
	}

	function customDocument(html: string): Promise<string> {
		if (cachedHtml !== html || !cachedDocument) {
			cachedHtml = html;
			cachedDocument = buildCustomDocument(html);
		}
		return cachedDocument;
	}

	$effect(() => {
		if (!customHtml) {
			documentHtml = null;
			customFailed = false;
			return;
		}
		let live = true;
		customDocument(customHtml)
			.then((html) => {
				if (live) documentHtml = html;
			})
			.catch(() => {
				if (live) customFailed = true;
			});
		return () => {
			live = false;
		};
	});

	function editorWindow(): any {
		return frame?.contentWindow as any;
	}

	function getText(): string {
		try {
			return editorWindow()?.GetText?.() ?? initialContent;
		} catch {
			return initialContent;
		}
	}

	function setText(text: string) {
		try {
			editorWindow()?.SetText?.(text);
		} catch {
			/* The editor document is not ready yet. */
		}
	}

	function clear() {
		try {
			editorWindow()?.ClearText?.();
		} catch {
			/* The editor document is not ready yet. */
		}
	}

	function setTheme(theme: string) {
		try {
			editorWindow()?.SetTheme?.(theme);
		} catch {
			/* ace throws when a theme module is not bundled; the old theme stays. */
		}
	}

	function focus() {
		try {
			editorWindow()?.editor?.focus?.();
		} catch {
			/* ignore */
		}
	}

	function resize() {
		try {
			editorWindow()?.editor?.resize?.();
		} catch {
			/* ignore */
		}
	}

	function handleLoad() {
		setText(initialContent);
		// The original calls SetTheme even for themes ace does not bundle.
		if (themeName) setTheme(themeName);
		onregister?.({ getText, setText, clear, setTheme, resize, focus });
	}
</script>

{#if documentHtml !== null}
	<iframe
		bind:this={frame}
		class="editor"
		title="Script editor"
		srcdoc={documentHtml}
		onload={handleLoad}
	></iframe>
{:else if !customHtml || customFailed}
	<iframe
		bind:this={frame}
		class="editor"
		title="Script editor"
		src="/editor/editor.html"
		onload={handleLoad}
	></iframe>
{/if}

<style>
	.editor {
		display: block;
		width: 100%;
		height: 100%;
		border: 0;
		background: #2d2d2d;
	}
</style>
