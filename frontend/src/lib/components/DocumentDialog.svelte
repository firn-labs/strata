<script lang="ts">
	import {
		api,
		type Classification,
		type DocumentType,
		type DocumentView,
		type Folder
	} from '#lib/api.ts';
	import { folderName, mayFile } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { typesFor } from '#lib/types.ts';
	import Dialog from './Dialog.svelte';
	import FieldInputs from './FieldInputs.svelte';

	interface Props {
		document: DocumentView;
		folders: Folder[];
		types: DocumentType[];
		/** Where to file it, if this needs more details than it has. */
		target?: string;
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { document, folders, types, target, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.document);

	const TIERS: Classification[] = ['public', 'internal', 'confidential', 'strictly_confidential'];

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = document;
	let title = $state(before.title);
	let type = $state(before.doc_type ?? '');
	let keywords = $state(before.keywords.join(', '));
	// svelte-ignore state_referenced_locally
	let folder = $state(target ?? before.folder ?? '');
	let classification = $state(before.classification);
	/** What the type asks for, by key; everything else is in `metadata`. */
	let values = $state<Record<string, string>>({});
	let metadata = $state(Object.entries(before.metadata).map(([name, value]) => ({ name, value })));

	const accepted = $derived(folders.find(({ path }) => path === folder)?.doc_types ?? []);
	const choices = $derived(typesFor(types, accepted));
	const fields = $derived(types.find(({ name }) => name === type)?.fields ?? []);
	sort(before.doc_type ?? '');

	function choose(next: string) {
		type = next;
		sort(next);
	}

	/** Nothing entered gets lost when the type changes. */
	function sort(name: string) {
		const keys = types.find((t) => t.name === name)?.fields.map(({ key }) => key) ?? [];
		const all = [...Object.entries(values).map(([name, value]) => ({ name, value })), ...metadata];
		values = Object.fromEntries(
			all.filter((entry) => keys.includes(entry.name)).map(({ name, value }) => [name, value])
		);
		metadata = all.filter(({ name, value }) => !keys.includes(name) && (name || value));
	}

	const places = $derived(folders.filter((f) => mayFile(f) || f.path === before.folder));
	const named = $derived(metadata.filter(({ name }) => name.trim()));
	const names = $derived([
		...named.map(({ name }) => name.trim()),
		...fields.map(({ key }) => key)
	]);
	const twice = $derived(new Set(names).size < names.length);

	async function submit() {
		if (classification !== before.classification) await api.classify(before.id, classification);
		// At once, because each folder has its own idea of what is complete.
		await api.updateDocument(before.id, {
			folder: folder && folder !== before.folder ? folder : undefined,
			title: title.trim(),
			doc_type: type,
			keywords: [
				...new Set(
					keywords
						.split(',')
						.map((word) => word.trim())
						.filter(Boolean)
				)
			],
			metadata: Object.fromEntries([
				...named.map(({ name, value }) => [name.trim(), value.trim()]),
				...Object.entries(values).filter(([, value]) => value)
			])
		});
		await ondone();
	}
</script>

<Dialog
	title={target ? t.refile(before.title, folderName(target)) : t.editTitle}
	action={i18n.t.save}
	disabled={!title.trim() || twice}
	{submit}
	{onclose}
>
	{#if target}<p>{t.refileText}</p>{/if}
	<label class="label">
		{t.titleField}
		<input class="field" bind:value={title} required />
	</label>
	<label class="label">
		{t.type}
		<select
			class="field"
			bind:value={() => (accepted.length && !accepted.includes(type) ? '' : type), choose}
			required={accepted.length > 0}
		>
			<option value="">{accepted.length ? i18n.t.filing.chooseType : i18n.t.filing.noType}</option>
			{#each choices as { name } (name)}<option value={name}>{name}</option>{/each}
		</select>
		{#if accepted.length}<span class="hint">{t.typeHint(accepted.join(', '))}</span>{/if}
	</label>
	<FieldInputs {fields} bind:values complete={folder !== '' || before.status !== 'draft'} />
	<label class="label">
		{t.keywords}
		<input class="field" bind:value={keywords} />
		<span class="hint">{t.keywordsHint}</span>
	</label>
	{#if before.permitted.includes('classify')}
		<label class="label">
			{t.classification}
			<select class="field" bind:value={classification}>
				{#each TIERS as tier (tier)}
					<option value={tier}>{i18n.t.classification[tier]}</option>
				{/each}
			</select>
		</label>
	{/if}
	{#if before.permitted.includes('move')}
		<label class="label">
			{t.folder}
			<select class="field" bind:value={folder}>
				{#if !before.folder}<option value="">{i18n.t.nav.unfiled}</option>{/if}
				{#each places as { id, path } (id)}<option value={path}>{path.slice(1)}</option>{/each}
			</select>
			{#if folder !== (before.folder ?? '')}<span class="hint">{t.folderHint}</span>{/if}
		</label>
	{/if}
	<fieldset class="flex flex-col gap-2">
		<legend class="mb-1 font-medium">{t.metadata}</legend>
		{#each metadata as entry, i (entry)}
			<div class="flex gap-2">
				<input
					class="field"
					aria-label={t.metadataName}
					placeholder={t.metadataName}
					bind:value={entry.name}
				/>
				<input
					class="field"
					aria-label={t.metadataValue}
					placeholder={t.metadataValue}
					bind:value={entry.value}
				/>
				<button type="button" class="btn" onclick={() => metadata.splice(i, 1)}>
					{i18n.t.remove}
				</button>
			</div>
		{/each}
		{#if twice}<p class="text-alarm">{t.metadataTwice}</p>{/if}
		<button
			type="button"
			class="btn self-start"
			onclick={() => metadata.push({ name: '', value: '' })}
		>
			{t.addMetadata}
		</button>
	</fieldset>
</Dialog>
