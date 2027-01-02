<script lang="ts" module>
	import type { Node } from '@xyflow/svelte';
	import type { Actions, Shown } from './editing.ts';

	export type CardNode = Node<{ step: Shown; selected: boolean; actions: Actions }, 'card'>;
</script>

<script lang="ts">
	import { Handle, Position, type NodeProps } from '@xyflow/svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Icon from '../Icon.svelte';
	import StepFace from './StepFace.svelte';

	let { data }: NodeProps<CardNode> = $props();
	const { step, selected, actions } = $derived(data);
	const t = $derived(i18n.t.flows);
	const connectable = $derived(!!actions.connect);
</script>

<!-- Its size is NODE in flow.ts. -->
<div class="pointer-events-auto h-32 w-70">
	{#if step.node.kind !== 'trigger'}
		<Handle type="target" position={Position.Top} isConnectable={connectable} />
	{/if}
	<button
		type="button"
		class="flex h-22 w-full items-start gap-2.5 rounded-lg border px-3 py-2.5 text-left {selected
			? 'border-glacier shadow-[0_0_0_2px_var(--color-glacier)]'
			: 'border-edge hover:border-glacier'} {step.node.kind === 'trigger' ? 'bg-ice' : 'bg-white'}"
		aria-pressed={selected}
		data-step={step.node.id}
		onclick={() => actions.select(step.node.id)}
	>
		<StepFace {step} clamp />
	</button>
	<div class="flex justify-around">
		{#each step.exits as { exit, label } (exit)}
			<div class="relative -mt-px">
				{#if actions.add}
					<button
						type="button"
						class="flex h-7 min-w-10 items-center justify-center gap-1 rounded-b-md border border-t-0 border-edge bg-white px-2 text-sm font-medium hover:bg-ice"
						aria-label={t.node.addAfter(step.title, label)}
						onclick={() => actions.add?.(step.node.id, exit)}
					>
						{label}
						<Icon name="plus" size={14} />
					</button>
				{:else if label}
					<span
						class="flex h-7 items-center rounded-b-md border border-t-0 border-edge bg-white px-2 text-sm font-medium"
					>
						{label}
					</span>
				{/if}
				<Handle
					type="source"
					id={exit ?? 'next'}
					position={Position.Bottom}
					isConnectable={connectable}
				/>
			</div>
		{/each}
	</div>
</div>
