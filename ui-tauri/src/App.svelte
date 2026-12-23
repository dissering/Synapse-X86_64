<script lang="ts">
	import { onMount, type Component } from 'svelte';
	import EditorRoute from './routes/EditorRoute.svelte';
	import ConsoleRoute from './routes/ConsoleRoute.svelte';
	import OptionsRoute from './routes/OptionsRoute.svelte';
	import ScriptHubRoute from './routes/ScriptHubRoute.svelte';
	import ClientManagerRoute from './routes/ClientManagerRoute.svelte';
	import MessageBoxHost from './lib/components/dialogs/MessageBoxHost.svelte';
	import InputBoxHost from './lib/components/dialogs/InputBoxHost.svelte';

	function parseRoute(): string {
		const injected = (window as unknown as { __synapseInitialRoute?: unknown })
			.__synapseInitialRoute;
		if (typeof injected === 'string' && injected) {
			return injected.replace(/^\/+/, '').split('?')[0];
		}
		const hash = window.location.hash.replace(/^#\/?/, '');
		return hash.split('?')[0];
	}

	let route = $state(parseRoute());

	const views: Record<string, Component> = {
		'': EditorRoute,
		console: ConsoleRoute,
		options: OptionsRoute,
		scripthub: ScriptHubRoute,
		clientmanager: ClientManagerRoute
	};

	let View = $derived(views[route] ?? EditorRoute);

	onMount(() => {
		const onHash = () => {
			route = parseRoute();
		};
		window.addEventListener('hashchange', onHash);
		return () => window.removeEventListener('hashchange', onHash);
	});
</script>

<View />
<MessageBoxHost />
<InputBoxHost />
