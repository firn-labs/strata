<script lang="ts">
	import { api, type DocumentType, type FieldKind } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { keyFrom } from '#lib/types.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		/** The type to change; without one, a new one is created. */
		type?: DocumentType;
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { type, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.types);

	const KINDS: FieldKind[] = ['text', 'number', 'date', 'boolean', 'choice'];

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = type;
	let name = $state(before?.name ?? '');
	let fields = $state(
		(before?.fields ?? []).map(({ options = [], ...field }) => ({
			...field,
			options: options.join('\n')
		}))
	);
	let removing = $state(false);

	function move(from: number, to: number) {
		const [field] = fields.splice(from, 1);
		fields.splice(to, 0, field);
	}

	async function submit() {
		if (removing && before) {
			await api.deleteType(before.name);
			return ondone();
		}
		// Documents know fields by their key, so an existing one keeps it.
		const taken = fields.map(({ key }) => key).filter(Boolean);
		const definition = {
			name: name.trim(),
			fields: fields.map(({ options, ...field }) => {
				const key = field.key || keyFrom(field.label, taken);
				if (!field.key) taken.push(key);
				const lines = options.split('\n').map((line) => line.trim());
				return {
					...field,
					key,
					options: field.kind === 'choice' ? [...new Set(lines.filter(Boolean))] : []
				};
			})
		};
		await (before ? api.updateType(before.name, definition) : api.createType(definition));
		await ondone();
	}
</script>

{#if removing && before}
	<Dialog
		title={t.remove}
		action={t.remove}
		danger
		errors={{ 409: t.inUse }}
		{submit}
		onclose={() => onclose()}
	>
		<p>{t.removeText(before.name)}</p>
	</Dialog>
{:else}
	<Dialog
		title={before ? t.editTitle(before.name) : t.create}
		action={before ? i18n.t.save : t.create}
		errors={{ 409: t.exists }}
		{submit}
		onclose={() => !removing && onclose()}
	>
		<label class="label">
			{t.name}
			<input class="field" bind:value={name} maxlength="100" pattern=".*\S.*" required />
		</label>
		<fieldset class="flex flex-col gap-3">
			<legend class="mb-1 font-medium">{t.fields}</legend>
			<p class="hint">{t.fieldsHint}</p>
			{#each fields as field, i (field)}
				{const label = $derived(field.label || t.newField)}
				<div role="group" aria-label={label} class="flex flex-col gap-2.5 rounded-md bg-frost p-3">
					<div class="flex flex-wrap gap-2.5">
						<label class="label min-w-40 flex-1">
							{t.label}
							<input
								class="field"
								bind:value={field.label}
								maxlength="100"
								pattern=".*\S.*"
								required
							/>
						</label>
						<label class="label w-40">
							{t.kind}
							<select class="field" bind:value={field.kind}>
								{#each KINDS as kind (kind)}<option value={kind}>{t.kinds[kind]}</option>{/each}
							</select>
						</label>
					</div>
					{#if field.kind === 'choice'}
						<label class="label">
							{t.options}
							<textarea class="field py-2" rows="3" bind:value={field.options} required></textarea>
							<span class="hint">{t.optionsHint}</span>
						</label>
					{/if}
					<div class="flex flex-wrap items-center gap-2">
						<label class="mr-auto flex min-h-11 items-center gap-2.5">
							<input type="checkbox" class="check" bind:checked={field.required} />
							{t.required}
						</label>
						<button
							type="button"
							class="btn-icon"
							aria-label="{t.up}: {label}"
							disabled={i === 0}
							onclick={() => move(i, i - 1)}
						>
							<span aria-hidden="true">↑</span>
						</button>
						<button
							type="button"
							class="btn-icon"
							aria-label="{t.down}: {label}"
							disabled={i === fields.length - 1}
							onclick={() => move(i, i + 1)}
						>
							<span aria-hidden="true">↓</span>
						</button>
						<button
							type="button"
							class="btn"
							aria-label="{i18n.t.remove}: {label}"
							onclick={() => fields.splice(i, 1)}
						>
							{i18n.t.remove}
						</button>
					</div>
				</div>
			{/each}
			<button
				type="button"
				class="btn self-start"
				onclick={() =>
					fields.push({ key: '', label: '', kind: 'text', required: false, options: '' })}
			>
				{t.addField}
			</button>
		</fieldset>
		{#if before}<p class="hint">{t.notRetroactive}</p>{/if}
		{#snippet extra()}
			{#if before}
				<button type="button" class="btn text-alarm" onclick={() => (removing = true)}>
					{t.remove}
				</button>
			{/if}
		{/snippet}
	</Dialog>
{/if}
