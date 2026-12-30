<script lang="ts">
	import type { Version } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { layerHeights } from '#lib/layers.ts';

	interface Props {
		/** Oldest first. */
		versions: Version[];
		/** Number of the version on display. */
		shown: number | null;
		nameOf: (user: string) => string;
		onshow: (version: number) => void;
	}
	let { versions, shown, nameOf, onshow }: Props = $props();
	const t = $derived(i18n.t.document);

	const COLORS = ['#b9d6df', '#c5dde4', '#d0e3e9', '#dae9ee', '#e3eef2'];
	const heights = $derived(
		layerHeights(
			versions.map((v) => v.created_at),
			new Date()
		)
	);
	const layers = $derived(
		versions
			.map((version, i) => ({
				...version,
				height: heights[i],
				note:
					version.comment ||
					(version.restored_from !== null
						? t.restoredFrom(version.restored_from)
						: version.version === 1
							? t.firstVersion
							: '')
			}))
			.reverse()
	);
</script>

<ol reversed class="flex flex-col gap-[3px] overflow-hidden rounded-lg">
	{#each layers as layer, depth (layer.version)}
		{const active = $derived(layer.version === shown)}
		<li class={active ? '' : 'mr-4'}>
			<button
				aria-pressed={active}
				class="flex w-full flex-col justify-center rounded-sm px-4 py-2 text-left leading-snug outline-offset-[-4px] {active
					? 'bg-glacier text-white'
					: ''}"
				style:min-height="{layer.height}px"
				style:background-color={active ? undefined : COLORS[Math.min(depth, COLORS.length - 1)]}
				onclick={() => onshow(layer.version)}
			>
				<span class="font-bold">
					{t.version(layer.version)}{#if depth === 0},&#32;{t.current}{/if}
				</span>
				{#if layer.note}<span class="text-sm break-words">{layer.note}</span>{/if}
				<span class="text-sm">{nameOf(layer.created_by)}, {i18n.date(layer.created_at)}</span>
			</button>
		</li>
	{/each}
</ol>
