<script lang="ts">
	import { Panel, useSvelteFlow } from '@xyflow/svelte';
	import { NODE } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Icon from '../Icon.svelte';

	interface Props {
		selected: string | undefined;
		places: Map<string, { x: number; y: number }>;
	}
	let { selected, places }: Props = $props();
	const t = $derived(i18n.t.flows.editor);
	const { zoomIn, zoomOut, fitView, setCenter, getViewport } = useSvelteFlow();

	const quiet = matchMedia('(prefers-reduced-motion: reduce)').matches;
	const duration = quiet ? 0 : 200;
	let root: HTMLElement;

	/** Steps chosen elsewhere, or just added, come into view. */
	$effect(() => {
		const place = selected && places.get(selected);
		const canvas = root.closest('.svelte-flow');
		if (!place || !canvas) return;
		const { x, y, zoom } = getViewport();
		const [left, top] = [place.x * zoom + x, place.y * zoom + y];
		const visible =
			left >= 0 &&
			top >= 0 &&
			left + NODE.width * zoom <= canvas.clientWidth &&
			top + NODE.height * zoom <= canvas.clientHeight;
		if (visible) return;
		setCenter(place.x + NODE.width / 2, place.y + NODE.height / 2, { zoom, duration });
	});
</script>

<Panel position="bottom-left">
	<div
		bind:this={root}
		role="group"
		aria-label={t.zoom}
		class="flex rounded-md border border-edge bg-white"
	>
		<button
			type="button"
			class="btn-icon"
			aria-label={t.zoomOut}
			title={t.zoomOut}
			onclick={() => zoomOut({ duration })}
		>
			<svg aria-hidden="true" width="18" height="18" viewBox="0 0 20 20">
				<path d="M4.5 10h11" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" />
			</svg>
		</button>
		<button
			type="button"
			class="btn-icon"
			aria-label={t.zoomIn}
			title={t.zoomIn}
			onclick={() => zoomIn({ duration })}
		>
			<Icon name="plus" />
		</button>
		<button
			type="button"
			class="min-h-11 px-3 text-sm font-medium hover:bg-ice"
			onclick={() => fitView({ maxZoom: 1, padding: '32px', duration })}
		>
			{t.fit}
		</button>
	</div>
</Panel>
