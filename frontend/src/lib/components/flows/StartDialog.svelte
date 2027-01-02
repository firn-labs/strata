<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { asksForDocument, isManual } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { describe, type Names } from '#lib/words.ts';
	import { workflow, type Flow } from '#lib/workflow.ts';
	import Dialog from '../Dialog.svelte';
	import DocumentPicker from './DocumentPicker.svelte';

	interface Props {
		/** The flow, or those to choose from. */
		flows: Flow[];
		names: Names;
		/** The document, if it is clear which. */
		document?: string;
		onclose: () => void;
	}
	let { flows, names, document, onclose }: Props = $props();
	const t = $derived(i18n.t.flows.startDialog);

	// svelte-ignore state_referenced_locally (only what the dialog starts with)
	let id = $state(flows[0]?.id ?? '');
	let picked = $state('');
	let start = $state('');

	const flow = $derived(flows.find((flow) => flow.id === id));
	const starts = $derived(
		(flow?.nodes ?? []).filter(({ kind, config }) => kind === 'trigger' && isManual(config))
	);
	const trigger = $derived(starts.find((node) => node.id === start) ?? starts[0]);
	const needed = $derived(!!flow && !!trigger && asksForDocument(flow, trigger.id));

	/** What comes after it tells two ways to start apart. */
	function label(node: (typeof starts)[number]): string {
		const next = flow?.edges.find(({ from }) => from === node.id)?.to;
		const after = flow?.nodes.find(({ id }) => id === next);
		return after ? describe(after, names).title : node.id;
	}

	async function submit() {
		if (!flow || !trigger) return;
		const about = document ?? (picked || undefined);
		const run = await workflow.startRun(flow.id, { trigger: trigger.id, document: about });
		notice.show(t.started);
		await goto(resolve('/(app)/runs/[id]', { id: run.id }));
	}
</script>

<Dialog
	title={document || !flow ? t.pick : t.title(flow.name)}
	action={t.action}
	disabled={!trigger || (needed && !document && !picked)}
	{submit}
	{onclose}
>
	{#if flow}
		{#if document}
			<label class="label">
				{t.which}
				<select class="field" bind:value={id}>
					{#each flows as { id, name } (id)}<option value={id}>{name}</option>{/each}
				</select>
			</label>
		{/if}
		{#if starts.length > 1}
			<label class="label">
				{t.trigger}
				<select class="field" bind:value={() => trigger?.id, (id) => (start = id ?? '')}>
					{#each starts as node (node.id)}<option value={node.id}>{label(node)}</option>{/each}
				</select>
			</label>
		{/if}
		{#if !document}<DocumentPicker bind:value={picked} required={needed} />{/if}
	{:else}
		<p>{t.none}</p>
	{/if}
</Dialog>
