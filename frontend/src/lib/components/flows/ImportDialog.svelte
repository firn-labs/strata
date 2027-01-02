<script lang="ts">
	import { ApiError } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { workflow, type FlowExport } from '#lib/workflow.ts';
	import Dialog from '../Dialog.svelte';

	let { onclose, ondone }: { onclose: () => void; ondone: () => Promise<void> } = $props();
	const t = $derived(i18n.t.flows.importDialog);

	let files = $state<FileList>();
	let conflict = $state<'fail' | 'skip' | 'replace'>('fail');

	async function submit() {
		const file = files?.[0];
		if (!file) return;
		let content: FlowExport;
		try {
			content = JSON.parse(await file.text());
		} catch {
			throw new ApiError(415, '');
		}
		const { imported, replaced } = await workflow.importFlows(content, conflict);
		notice.show(t.done(imported.length + replaced.length));
		await ondone();
	}
</script>

<Dialog
	title={i18n.t.flows.import}
	action={i18n.t.flows.import}
	errors={{ 409: t.exists, 415: t.unreadable }}
	{submit}
	{onclose}
>
	<label class="label">
		{t.file}
		<input
			class="field py-2 file:mr-3 file:rounded file:border-0 file:bg-ice file:px-3 file:py-1 file:font-medium"
			type="file"
			accept=".json,application/json"
			bind:files
			required
		/>
	</label>
	<label class="label">
		{t.conflict}
		<select class="field" bind:value={conflict}>
			{#each ['fail', 'skip', 'replace'] as const as choice (choice)}
				<option value={choice}>{t[choice]}</option>
			{/each}
		</select>
	</label>
	<p class="hint">{t.note}</p>
</Dialog>
