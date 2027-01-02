<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, folderExportUrl, type FolderDetails } from '#lib/api.ts';
	import Dialog from '#lib/components/Dialog.svelte';
	import DocumentBrowser from '#lib/components/DocumentBrowser.svelte';
	import FolderDialog from '#lib/components/FolderDialog.svelte';
	import FolderTypesDialog from '#lib/components/FolderTypesDialog.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import Menu from '#lib/components/Menu.svelte';
	import { download } from '#lib/download.ts';
	import { folderName, mayFile, parentPath } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.folder);

	let dialog = $state<'create' | 'change' | 'remove' | { types: FolderDetails }>();
	const close = () => (dialog = undefined);

	const name = $derived(folderName(data.folder.path));
	const above = $derived(parentPath(data.folder.path));
	const inside = $derived(data.folders.filter((f) => parentPath(f.path) === data.folder.path));
	const manages = $derived(data.folder.level === 'manage');

	async function editTypes() {
		try {
			dialog = { types: await api.folder(data.folder.id) };
		} catch (error) {
			notice.show(i18n.error(error), true);
		}
	}

	function exportAll() {
		download(folderExportUrl(data.folder.id), `${name}.zip`);
		notice.show(t.exporting);
	}

	const menu = $derived([
		...(manages ? [{ label: t.types, run: editTypes }] : []),
		...(manages ? [{ label: t.change, run: () => (dialog = 'change') }] : []),
		{ label: t.export, run: exportAll },
		...(manages ? [{ label: t.remove, run: () => (dialog = 'remove'), danger: true }] : [])
	]);

	async function remove() {
		await api.deleteFolder(data.folder.id);
		await goto(resolve('/(app)'), { invalidate: ['strata:folders'] });
		await invalidate('strata:folders');
	}
</script>

<svelte:head><title>{name} – Strata</title></svelte:head>

{#key data.folder.id}
	<DocumentBrowser
		title={name}
		subtitle={above?.slice(1).replaceAll('/', ' / ')}
		folder={data.folder.path}
		mayFile={mayFile(data.folder)}
		documents={data.documents}
		nameOf={data.nameOf}
	>
		{#snippet actions()}
			{#if manages}
				<a class="btn" href={resolve('/(app)/folders/[id]/access', { id: data.folder.id })}>
					{t.access}
				</a>
			{/if}
			{#if mayFile(data.folder)}
				<button class="btn" onclick={() => (dialog = 'create')}>{t.create}</button>
			{/if}
			<Menu items={menu} />
		{/snippet}
		{#snippet intro()}
			{#if data.folder.doc_types.length}
				<p class="text-muted">{t.takes(data.folder.doc_types.join(', '))}</p>
			{/if}
			{#if data.folder.level === null}<p class="text-muted">{t.noAccess}</p>{/if}
			{#if inside.length}
				<ul
					aria-label={t.subfolders}
					class="divide-y divide-line {data.folder.level === null ? '' : 'md:hidden'}"
				>
					{#each inside as { id, path } (id)}
						<li>
							<a
								class="flex min-h-12 items-center gap-3"
								href={resolve('/(app)/folders/[id]', { id })}
							>
								<span class="text-glacier"><Icon name="folder" size={22} /></span>
								{folderName(path)}
							</a>
						</li>
					{/each}
				</ul>
			{/if}
		{/snippet}
	</DocumentBrowser>
{/key}

{#if dialog === 'create' || dialog === 'change'}
	<FolderDialog
		folders={data.folders}
		administrator={data.me.administrator}
		folder={dialog === 'change' ? data.folder : undefined}
		parent={data.folder.path}
		onclose={close}
	/>
{:else if typeof dialog === 'object'}
	<FolderTypesDialog
		folder={dialog.types}
		folders={data.folders}
		types={data.types}
		onclose={close}
	/>
{:else if dialog === 'remove'}
	<Dialog
		title={t.remove}
		action={t.remove}
		danger
		errors={{ 409: t.notEmpty }}
		submit={remove}
		onclose={close}
	>
		<p>{t.removeText(name)}</p>
	</Dialog>
{/if}
