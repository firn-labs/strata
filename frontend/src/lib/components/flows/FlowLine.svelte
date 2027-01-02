<script lang="ts">
	import { BaseEdge, type Edge, type EdgeProps } from '@xyflow/svelte';
	import { route } from '#lib/flow.ts';

	type Line = Edge<{ lane?: { x: number; y: number }[] }, 'line'>;
	let { id, sourceX, sourceY, targetX, targetY, markerEnd, data }: EdgeProps<Line> = $props();
	const path = $derived(
		route({ x: sourceX, y: sourceY }, { x: targetX, y: targetY }, data?.lane ?? [])
	);
</script>

<BaseEdge {id} {path} {markerEnd} />
