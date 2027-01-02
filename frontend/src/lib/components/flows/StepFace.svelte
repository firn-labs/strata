<script lang="ts">
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Icon from '../Icon.svelte';
	import type { Shown } from './editing.ts';
	import { iconOf } from './look.ts';

	let { step, clamp = false }: { step: Shown; clamp?: boolean } = $props();
	const t = $derived(i18n.t.flows);
</script>

<span class={step.node.kind === 'trigger' ? 'text-glacier' : 'text-muted'}>
	<Icon name={iconOf(step.node)} />
</span>
<span class="min-w-0 flex-1">
	<span class="block leading-tight font-semibold {clamp ? 'truncate' : ''}">{step.title}</span>
	<span class="mt-0.5 text-sm break-words text-muted {clamp ? 'line-clamp-2' : 'block'}">
		{step.text}
	</span>
</span>
{#if step.state !== 'fine'}
	<span class="text-amber">
		<Icon name="warning" />
		<span class="sr-only">
			({step.state === 'problem' ? t.node.incomplete : t.editor.hints})
		</span>
	</span>
{/if}
