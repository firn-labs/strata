<script lang="ts">
	import { api, type DocumentType } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { TYPE_TEMPLATES, typeFrom, type TypeTemplate } from '#lib/setup.ts';
	import StepForm from './StepForm.svelte';

	let { types, next }: { types: DocumentType[]; next: () => Promise<void> } = $props();
	const t = $derived(i18n.t.setup);

	let chosen = $state<TypeTemplate[]>([]);
	/** Created just now, in case a later one fails and this is tried again. */
	const created: string[] = [];

	async function submit() {
		for (const template of chosen) {
			const type = typeFrom(template, t.templates);
			if (created.includes(type.name) || types.some(({ name }) => name === type.name)) continue;
			await api.createType(type);
			created.push(type.name);
		}
	}
</script>

<StepForm {submit} {next} errors={{ 409: i18n.t.types.exists }}>
	<fieldset class="flex flex-col gap-3">
		<legend class="mb-2 font-medium">{t.whichTypes}</legend>
		{#each TYPE_TEMPLATES as template (template)}
			{const type = $derived(typeFrom(template, t.templates))}
			<label class="flex gap-2.5">
				<input type="checkbox" class="check mt-0.5" value={template} bind:group={chosen} />
				<span>
					{type.name}
					<span class="hint block">{type.fields.map(({ label }) => label).join(', ')}</span>
				</span>
			</label>
		{/each}
	</fieldset>
	{#if types.length}
		<p class="hint">{t.typesExist(types.map(({ name }) => name).join(', '))}</p>
	{/if}
</StepForm>
