<script lang="ts">
	import type { Directory, Identity, Trustee } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { workflow, type Flow, type FlowLevel } from '#lib/workflow.ts';
	import Dialog from '../Dialog.svelte';
	import TrusteePicker from './TrusteePicker.svelte';

	interface Props {
		flow: Flow;
		me: Identity;
		directory: Directory;
		nameOf: (user: string) => string;
		onclose: () => void;
		ondone: (flow: Flow) => void;
	}
	let { flow, me, directory, nameOf, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.flows.accessDialog);

	// svelte-ignore state_referenced_locally (edited here until it is saved)
	let access = $state<Record<FlowLevel, Trustee[]>>({ run: [], edit: [], ...flow.access });

	const mine = (who: Trustee) =>
		who === 'anyone' || ('user' in who ? who.user === me.user : me.groups.includes(who.group));
	const losing = $derived(!me.administrator && !access.edit.some(mine));
</script>

<Dialog
	title={t.title(flow.name)}
	action={i18n.t.save}
	submit={async () => ondone(await workflow.setFlowAccess(flow.id, access))}
	{onclose}
>
	<TrusteePicker label={t.run} bind:value={access.run} {directory} {nameOf} />
	<TrusteePicker label={t.edit} bind:value={access.edit} {directory} {nameOf} />
	<p class="hint">{t.hint}</p>
	{#if losing}<p class="rounded-md bg-amber-pale px-3 py-2">{t.losing}</p>{/if}
</Dialog>
