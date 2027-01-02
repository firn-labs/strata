<script lang="ts">
	import { create, STEPS, type NewNode } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from '../Dialog.svelte';
	import Icon from '../Icon.svelte';
	import { iconOf } from './look.ts';

	interface Props {
		/** Steps it could go on with, and their titles. */
		existing: { id: string; title: string }[];
		add: (what: NewNode) => void;
		connect: (id: string) => void;
		onclose: () => void;
	}
	let { existing, add, connect, onclose }: Props = $props();
	const t = $derived(i18n.t.flows);

	let what = $state<(typeof STEPS)[number]>(STEPS[0]);
	let id = $state('');

	async function submit() {
		if (id) connect(id);
		else add(what);
	}
</script>

<Dialog title={t.node.addTitle} action={i18n.t.access.addAction} {submit} {onclose}>
	<fieldset class="flex flex-col gap-1">
		<legend class="sr-only">{t.node.addTitle}</legend>
		{#each STEPS as step (step)}
			<label
				class="flex min-h-11 items-center gap-3 rounded-md px-2.5 py-1.5 hover:bg-frost has-checked:bg-ice"
			>
				<input
					type="radio"
					class="check"
					name="what"
					value={step}
					checked={!id && what === step}
					onchange={() => ((what = step), (id = ''))}
				/>
				<span class="text-muted"><Icon name={iconOf(create(step, []))} /></span>
				<span class="leading-tight">
					<span class="block font-semibold">{t.kinds[step].name}</span>
					<span class="text-sm text-muted">{t.kinds[step].text}</span>
				</span>
			</label>
		{/each}
	</fieldset>
	{#if existing.length}
		<label class="label">
			{t.node.existing}
			<select class="field" bind:value={id}>
				<option value=""></option>
				{#each existing as { id, title } (id)}<option value={id}>{title}</option>{/each}
			</select>
		</label>
	{/if}
</Dialog>
