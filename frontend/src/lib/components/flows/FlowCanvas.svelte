<script lang="ts">
	import '@xyflow/svelte/dist/base.css';
	import { MarkerType, SvelteFlow, type Edge } from '@xyflow/svelte';
	import { edgeKey, layout, NODE, type Exit } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import type { FlowEdge } from '#lib/workflow.ts';
	import CanvasControls from './CanvasControls.svelte';
	import type { Actions, Shown } from './editing.ts';
	import FlowLine from './FlowLine.svelte';
	import FlowCard, { type CardNode } from './FlowCard.svelte';

	interface Props {
		/** In the order of the flow, which is also that of the tab key. */
		steps: Shown[];
		edges: FlowEdge[];
		selected: string | undefined;
		actions: Actions;
	}
	let { steps, edges, selected, actions }: Props = $props();

	const nodeTypes = { card: FlowCard };
	const edgeTypes = { line: FlowLine };
	const { places, lanes } = $derived(layout({ nodes: steps.map(({ node }) => node), edges }));
	const nodes = $derived(
		steps.map((step): CardNode => ({
			id: step.node.id,
			type: 'card',
			position: places.get(step.node.id)!,
			data: { step, selected: step.node.id === selected, actions },
			...NODE
		}))
	);
	const lines = $derived(
		edges.map((edge): Edge => ({
			id: edgeKey(edge),
			source: edge.from,
			sourceHandle: edge.branch ?? 'next',
			target: edge.to,
			type: 'line',
			data: { lane: lanes.get(edgeKey(edge)) },
			markerEnd: { type: MarkerType.ArrowClosed, color: 'var(--color-edge)', width: 18, height: 18 }
		}))
	);
	const exitOf = (handle: string | null | undefined) =>
		(handle === 'next' ? undefined : handle) as Exit;
</script>

<div role="region" aria-label={i18n.t.flows.editor.picture} class="h-full w-full bg-frost">
	<SvelteFlow
		{nodes}
		edges={lines}
		{nodeTypes}
		{edgeTypes}
		fitView
		fitViewOptions={{ maxZoom: 1, padding: '32px' }}
		minZoom={0.25}
		maxZoom={1.5}
		nodesDraggable={false}
		nodesConnectable={!!actions.connect}
		nodesFocusable={false}
		edgesFocusable={false}
		elementsSelectable={false}
		zoomOnDoubleClick={false}
		clickConnect={false}
		deleteKey={[]}
		selectionKey={[]}
		disableKeyboardA11y
		isValidConnection={({ source, target, sourceHandle }) =>
			actions.mayConnect(source, target, exitOf(sourceHandle))}
		onbeforeconnect={({ source, target, sourceHandle }) => {
			actions.connect?.(source, target, exitOf(sourceHandle));
			return false;
		}}
	>
		<CanvasControls {selected} {places} />
	</SvelteFlow>
</div>

<style>
	div :global(.svelte-flow) {
		--xy-background-color: transparent;
		--xy-edge-stroke: var(--color-edge);
		--xy-edge-stroke-width: 1.75;
		--xy-connectionline-stroke: var(--color-glacier);
		--xy-connectionline-stroke-width: 2;
		--xy-attribution-background-color: transparent;
	}
	div :global(.svelte-flow__attribution a) {
		display: block;
		padding: 0.4rem;
		color: var(--color-muted);
	}
	div :global(.svelte-flow__handle) {
		width: 0.625rem;
		height: 0.625rem;
		border: 2px solid white;
		border-radius: 50%;
		background: var(--color-edge);
	}
	div :global(.svelte-flow__handle.connectable:hover),
	div :global(.svelte-flow__handle.connectingto.valid) {
		background: var(--color-glacier);
	}
</style>
