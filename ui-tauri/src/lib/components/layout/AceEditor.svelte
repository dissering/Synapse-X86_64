<script lang="ts">
	import type { AceApi } from '../../../types/editor';

	let {
		initialContent = '',
		themeName = 'synapse',
		customHtml = null,
		opacity = 100,
		onregister
	}: {
		initialContent?: string;
		themeName?: string;
		customHtml?: string | null;
		opacity?: number;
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
	let loadSerial = 0;
	let readyTimer: ReturnType<typeof setTimeout> | undefined;

	function base64Utf8(text: string): string {
		const bytes = new TextEncoder().encode(text);
		let binary = '';
		const chunk = 0x8000;
		for (let index = 0; index < bytes.length; index += chunk) {
			binary += String.fromCharCode(...bytes.subarray(index, index + chunk));
		}
		return btoa(binary);
	}

	/** Legacy custom editor HTML may still reference the bundled Ace scripts. */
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

	$effect(() => {
		const value = opacity;
		void frame;
		applyOpacity(value);
	});

	function editorWindow(): any {
		return frame?.contentWindow as any;
	}

	function hasApi(): boolean {
		try {
			const win = editorWindow();
			return (
				!!win &&
				typeof win.GetText === 'function' &&
				typeof win.SetText === 'function' &&
				typeof win.ClearText === 'function'
			);
		} catch {
			return false;
		}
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
			/* The themed document is not ready yet. */
		}
	}

	function applyOpacity(value: number) {
		const percent = Math.min(100, Math.max(0, Number.isFinite(value) ? value : 100));
		try {
			const win = editorWindow();
			if (win && typeof win.SetOpacity === 'function') {
				win.SetOpacity(percent);
				if (frame) frame.style.opacity = '';
			} else if (frame) {
				// Legacy custom editor pages without SetOpacity fade as a whole.
				frame.style.opacity = String(percent / 100);
			}
		} catch {
			/* The editor document is not ready yet. */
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
			const win = editorWindow();
			if (typeof win?.Resize === 'function') win.Resize();
			else if (typeof win?.editor?.layout === 'function') win.editor.layout();
			else win?.editor?.resize?.();
		} catch {
			/* ignore */
		}
	}

	function waitForEditor(serial: number, attempt = 0) {
		if (readyTimer) {
			clearTimeout(readyTimer);
			readyTimer = undefined;
		}
		if (serial !== loadSerial) return;
		if (!hasApi()) {
			// Monaco is loaded by the AMD loader after the iframe load event.
			if (attempt < 240) {
				readyTimer = setTimeout(() => waitForEditor(serial, attempt + 1), 25);
			}
			return;
		}
		setText(initialContent);
		if (themeName) setTheme(themeName);
		applyOpacity(opacity);
		onregister?.({ getText, setText, clear, setTheme, resize, focus });
	}

	function handleLoad() {
		const serial = ++loadSerial;
		waitForEditor(serial);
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
		background: transparent;
	}
</style>
