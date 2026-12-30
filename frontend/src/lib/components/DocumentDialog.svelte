<script lang="ts">
	import { api, type Classification, type DocumentView, type Folder } from '#lib/api.ts';
	import { mayFile } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		document: DocumentView;
		folders: Folder[];
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { document, folders, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.document);

	const TIERS: Classification[] = ['public', 'internal', 'confidential', 'strictly_confidential'];

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = document;
	let title = $state(before.title);
	let type = $state(before.doc_type ?? '');
	let keywords = $state(before.keywords.join(', '));
	let folder = $state(before.folder ?? '');
	let classification = $state(before.classification);
	let metadata = $state(Object.entries(before.metadata).map(([name, value]) => ({ name, value })));

	const places = $derived(folders.filter((f) => mayFile(f) || f.path === before.folder));
	const named = $derived(metadata.filter(({ name }) => name.trim()));
	const twice = $derived(new Set(named.map(({ name }) => name.trim())).size < named.length);

	async function submit() {
		await api.updateDocument(before.id, {
			title: title.trim(),
			doc_type: type.trim(),
			keywords: [
				...new Set(
					keywords
						.split(',')
						.map((word) => word.trim())
						.filter(Boolean)
				)
			],
			metadata: Object.fromEntries(named.map(({ name, value }) => [name.trim(), value.trim()]))
		});
		// Moving comes last: it can take away the right to change anything.
		if (classification !== before.classification) await api.classify(before.id, classification);
		if (folder && folder !== before.folder) await api.updateDocument(before.id, { folder });
		await ondone();
	}
</script>

<Dialog
	title={t.editTitle}
	action={i18n.t.save}
	disabled={!title.trim() || twice}
	{submit}
	{onclose}
>
	<label class="label">
		{t.titleField}
		<input class="field" bind:value={title} required />
	</label>
	<label class="label">
		{t.type}
		<input class="field" bind:value={type} />
	</label>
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
