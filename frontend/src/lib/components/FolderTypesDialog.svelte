<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { api, type DocumentType, type Folder, type FolderDetails } from '#lib/api.ts';
	import { folderName, parentPath } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		folder: FolderDetails;
		folders: Folder[];
		types: DocumentType[];
		onclose: () => void;
	}
	let { folder, folders, types, onclose }: Props = $props();
	const t = $derived(i18n.t.folder);

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = folder.doc_types;
	// svelte-ignore state_referenced_locally
	const nested = parentPath(folder.path) !== null;
	let rule = $state<'inherit' | 'any' | 'only'>(
		before === null && nested ? 'inherit' : before?.length ? 'only' : 'any'
	);
	let chosen = $state([...(before ?? [])]);

	const above = $derived(parentPath(folder.path));
	const inherited = $derived(folders.find(({ path }) => path === above)?.doc_types ?? []);

	async function submit() {
		await api.setFolderTypes(
			folder.id,
			rule === 'inherit' ? null : rule === 'any' ? [] : [...chosen]
		);
		await invalidate('strata:folders');
	}
</script>

<Dialog
	title={t.typesTitle(folderName(folder.path))}
	action={i18n.t.save}
	disabled={rule === 'only' && !chosen.length}
	{submit}
	{onclose}
>
	<fieldset class="flex flex-col gap-1">
		<legend class="mb-1 font-medium">{t.typesQuestion}</legend>
		{#each ['inherit', 'any', 'only'] as const as option (option)}
			{#if option !== 'inherit' || above}
				<label class="flex min-h-9 items-center gap-2.5">
					<input type="radio" class="check" name="rule" value={option} bind:group={rule} />
					<span>
						{option === 'inherit'
							? t.typesInherit(folderName(above ?? ''))
							: option === 'any'
								? t.typesAny
								: t.typesOnly}
						{#if option === 'inherit'}
							<span class="hint">({inherited.join(', ') || t.typesAny})</span>
						{/if}
					</span>
				</label>
			{/if}
		{/each}
	</fieldset>
	{#if rule === 'only'}
		<fieldset class="ml-7">
			<legend class="sr-only">{t.typesOnly}</legend>
			{#each types as { name } (name)}
				<label class="flex min-h-9 items-center gap-2.5">
					<input type="checkbox" class="check" value={name} bind:group={chosen} />
					{name}
				</label>
			{:else}
				<p class="hint">{i18n.t.types.none}</p>
			{/each}
		</fieldset>
	{/if}
	<p class="hint">{t.typesHint}</p>
</Dialog>
