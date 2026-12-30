<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, type AccessList } from '#lib/api.ts';
	import AccessEditor from '#lib/components/AccessEditor.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t);
	const doc = $derived(data.document);

	async function save(access: AccessList | null) {
		await api.setDocumentAccess(doc.id, access);
		// Whoever took away their own access cannot open the document again.
		const visible = await api.document(doc.id).then(
			() => true,
			() => false
		);
		await goto(visible ? resolve('/(app)/documents/[id]', { id: doc.id }) : resolve('/(app)'));
	}
</script>

<svelte:head><title>{t.access.title(doc.title)} – Strata</title></svelte:head>

<div class="flex max-w-5xl flex-col gap-6 px-4 py-6 md:px-9 md:py-7">
	<header>
		<a class="link" href={resolve('/(app)/documents/[id]', { id: doc.id })}>
			{t.document.back(doc.title)}
		</a>
		<h1 class="mt-1 break-words">{t.access.title(doc.title)}</h1>
	</header>
	<AccessEditor
		access={doc.access}
		inherited={doc.folder ? t.access.inheritDocument : t.access.inheritUnfiled}
		me={data.me}
		directory={data.directory}
		nameOf={data.nameOf}
		{save}
	/>
</div>
