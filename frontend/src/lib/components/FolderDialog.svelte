<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type Folder } from '#lib/api.ts';
	import { filing } from '#lib/filing.svelte.ts';
	import { folderName, isWithin, mayFile, parentPath } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		folders: Folder[];
		administrator: boolean;
		/** The folder to rename or move; without one, a new one is created. */
		folder?: Folder;
		/** Where a new folder goes at first; empty for the top level. */
		parent?: string;
		onclose: () => void;
	}
	let { folders, administrator, folder, parent = '', onclose }: Props = $props();
	const t = $derived(i18n.t.folder);

	// svelte-ignore state_referenced_locally (only where the dialog starts)
	const start = folder
		? { name: folderName(folder.path), parent: parentPath(folder.path) ?? '' }
		: { name: '', parent };
	let name = $state(start.name);
	let place = $state(start.parent);

	// Where it is now stays possible, even if nothing else may be put there.
	const places = $derived(
		folders.filter(
			(f) => (mayFile(f) && !(folder && isWithin(f.path, folder.path))) || f.path === start.parent
		)
	);
	const valid = $derived(name.trim() !== '' && !name.includes('/'));

	async function submit() {
		const path = `${place}/${name.trim()}`;
		const { id } = folder ? await api.moveFolder(folder.id, path) : await api.createFolder(path);
		if (folder && filing.folder === folder.path) filing.folder = path;
		await invalidate('strata:folders');
		await goto(resolve('/(app)/folders/[id]', { id }));
	}
</script>

<Dialog
	title={folder ? t.change : t.createTitle}
	action={folder ? i18n.t.save : t.create}
	disabled={!valid}
	errors={{ 409: t.exists }}
	{submit}
	{onclose}
>
	<label class="label">
		{t.name}
		<!-- svelte-ignore a11y_autofocus (the dialog was opened to fill this in) -->
		<input class="field" bind:value={name} maxlength="200" autofocus required />
		{#if name && !valid}<span class="hint">{t.nameInvalid}</span>{/if}
	</label>
	<label class="label">
		{t.location}
		<select class="field" bind:value={place}>
			{#if administrator || start.parent === ''}<option value="">{t.topLevel}</option>{/if}
			{#each places as { id, path } (id)}<option value={path}>{path.slice(1)}</option>{/each}
		</select>
	</label>
	{#if !folder && place === ''}<p class="hint">{t.closed}</p>{/if}
</Dialog>
