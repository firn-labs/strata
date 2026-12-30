<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type AccessList } from '#lib/api.ts';
	import AccessEditor from '#lib/components/AccessEditor.svelte';
	import { folderName, parentPath } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t);

	const name = $derived(folderName(data.folder.path));
	const above = $derived(parentPath(data.folder.path));
	/** From the top down to this folder. */
	const way = $derived([data.folder, ...data.above].reverse());
	/** The list in force here, as far as we may know. */
	const deciding = $derived(
		[data.folder, ...data.above].find((f) => !('access' in f) || f.access !== null)
	);
	const back = $derived(resolve('/(app)/folders/[id]', { id: data.folder.id }));

	async function save(access: AccessList | null) {
		await api.setFolderAccess(data.folder.id, access);
		await invalidate('strata:folders');
		if (data.folders.find(({ id }) => id === data.folder.id)?.level !== 'manage') {
			await goto(resolve('/(app)'));
		} else {
			await invalidate('strata:access');
		}
	}
</script>

<svelte:head><title>{t.access.title(name)} – Strata</title></svelte:head>

<div class="flex max-w-5xl flex-col gap-6 px-4 py-6 md:px-9 md:py-7">
	<header>
		<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved above -->
		<a class="link" href={back}>{t.document.back(name)}</a>
		<h1 class="mt-1 break-words">{t.access.title(name)}</h1>
	</header>

	{#if data.above.length}
		<div>
			<p class="mb-2.5">{t.access.rule}</p>
			<ol class="flex flex-wrap gap-1">
				{#each way as step (step.id)}
					{const decides = $derived(step.id === deciding?.id && 'access' in step)}
					<li
						class="flex-1 basis-44 rounded-md px-4 py-3 {decides
							? 'bg-glacier text-white'
							: 'bg-frost'}"
					>
						<p class="font-bold break-words">{folderName(step.path)}</p>
						{#if 'access' in step}
							<p class="text-sm">
								{step.access ? t.access.listed : t.access.inherits}{#if decides},&#32;{t.access
										.appliesHere}{/if}
							</p>
						{/if}
					</li>
				{/each}
			</ol>
		</div>
	{/if}

	{#key data.folder}
		<AccessEditor
			access={data.folder.access}
			inherited={above ? t.access.inheritFolder(folderName(above)) : t.access.inheritTop}
			me={data.me}
			directory={data.directory}
			nameOf={data.nameOf}
			{save}
		/>
	{/key}
</div>
