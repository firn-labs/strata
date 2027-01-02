<script lang="ts">
	import { afterNavigate, beforeNavigate, goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api, ApiError, whenSignedOut, type DocumentView } from '#lib/api.ts';
	import DocumentDialog from '#lib/components/DocumentDialog.svelte';
	import FolderTree from '#lib/components/FolderTree.svelte';
	import Icon, { type IconName } from '#lib/components/Icon.svelte';
	import Logo from '#lib/components/Logo.svelte';
	import { carriesFiles, filing } from '#lib/filing.svelte.ts';
	import { buildTree, folderName, type FolderNode } from '#lib/folders.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { inbox } from '#lib/inbox.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';

	let { data, children } = $props();
	const t = $derived(i18n.t);
	const tree = $derived(buildTree(data.folders, i18n.locale));

	/** On small screens, the folders are behind a button. */
	let navOpen = $state(false);

	const tasks = $derived(inbox.tasks ? t.tasks.count(inbox.tasks) : '');
	const unread = $derived(inbox.unread ? t.notifications.count(inbox.unread) : '');

	const current = $derived(
		page.route.id?.startsWith('/(app)/folders') ? page.params.id : undefined
	);

	// The session ran out. Afterwards, continue where we are.
	whenSignedOut(() => {
		filing.sending = false;
		const next = encodeURIComponent(page.url.pathname + page.url.search);
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- with a query
		goto(`${resolve('sign-in')}?next=${next}`);
	});

	beforeNavigate((navigation) => {
		if (!filing.sending) return;
		// The browser asks in its own words when leaving for good.
		if (navigation.willUnload || !confirm(t.filing.leave)) navigation.cancel();
	});
	afterNavigate(() => {
		navOpen = false;
		inbox.refresh();
	});
	$effect(() => inbox.watch());

	async function signOut() {
		await api.signOut().catch(() => {});
		await goto(resolve('sign-in'));
	}

	/** A document that needs more details before it may go to `folder`. */
	let unfit = $state<{ document: DocumentView; folder: FolderNode }>();

	async function moved(title: string, folder: FolderNode) {
		notice.show(t.documents.moved(title, folder.name));
		await invalidate('strata:documents');
	}

	async function refile(document: { id: string; title: string }, folder: FolderNode) {
		try {
			try {
				await api.updateDocument(document.id, { folder: folder.path });
			} catch (error) {
				if (!(error instanceof ApiError && error.unfit)) throw error;
				unfit = { document: await api.document(document.id), folder };
				return;
			}
			await moved(document.title, folder);
		} catch (error) {
			notice.show(i18n.error(error, { 403: t.document.locked }), true);
		}
	}

	async function fileInto(folder: FolderNode, files: File[], skipped: boolean) {
		filing.start(folder.path, files, skipped);
		await goto(resolve('/(app)/folders/[id]', { id: folder.id }));
	}

	async function search(event: SubmitEvent) {
		event.preventDefault();
		const form = event.currentTarget as HTMLFormElement;
		const text = String(new FormData(form).get('text')).trim();
		form.reset();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- with a query
		await goto(`${resolve('search')}?${new URLSearchParams({ text })}`);
	}

	/** A file dropped next to its target must not replace the page. */
	function contain(event: DragEvent) {
		if (!carriesFiles(event) || event.defaultPrevented) return;
		event.preventDefault();
		if (event.dataTransfer) event.dataTransfer.dropEffect = 'none';
	}
</script>

<svelte:window ondragover={contain} ondrop={contain} />

{#snippet entry(href: string, icon: IconName, label: string, count = '')}
	{const active = $derived(page.url.pathname === href)}
	<!-- eslint-disable svelte/no-navigation-without-resolve -- callers resolve it -->
	<a
		{href}
		aria-current={active ? 'page' : undefined}
		class="flex min-h-10 items-center gap-2.5 rounded-md px-2.5 {active
			? 'bg-white font-semibold'
			: 'hover:bg-white/60'}"
	>
		<span class={active ? 'text-glacier' : 'text-muted'}><Icon name={icon} /></span>
		{label}
		{#if count}
			<span class="ml-auto rounded-full bg-glacier px-2 text-sm font-semibold text-white">
				<span aria-hidden="true">{parseInt(count)}</span><span class="sr-only">({count})</span>
			</span>
		{/if}
	</a>
	<!-- eslint-enable svelte/no-navigation-without-resolve -->
{/snippet}

<a href="#content" class="btn sr-only z-50 focus:not-sr-only focus:absolute focus:m-2">
	{t.nav.skip}
</a>

<div class="flex min-h-screen flex-col md:flex-row">
	<header class="flex items-center gap-2 bg-ice px-3 py-2 md:hidden">
		<button
			class="btn-icon"
			aria-expanded={navOpen}
			aria-controls="nav"
			aria-label={navOpen ? t.nav.close : t.nav.open}
			onclick={() => (navOpen = !navOpen)}
		>
			<Icon name={navOpen ? 'close' : 'menu'} size={22} />
		</button>

		<a href={resolve('/(app)')}><Logo /></a>
		{#if tasks}
			<a class="link ml-auto px-2 py-2.5 font-semibold" href={resolve('tasks')}>{tasks}</a>
		{/if}
	</header>

	<nav
		id="nav"
		aria-label={t.nav.folders}
		class="flex-col bg-ice px-3 pt-5 pb-4 text-[0.9375rem] md:sticky md:top-0 md:flex md:h-screen md:w-64 md:shrink-0 {navOpen
			? 'flex'
			: 'hidden'}"
	>
		<a href={resolve('/(app)')} class="mb-4 hidden px-2.5 md:block"><Logo /></a>
		<div class="mb-3">
			{#if page.route.id === '/(app)/search'}
				{@render entry(resolve('search'), 'search', t.nav.search)}
			{:else}
				<form role="search" onsubmit={search} class="relative">
					<span class="pointer-events-none absolute top-2.5 left-2.5 text-muted">
						<Icon name="search" />
					</span>
					<input
						type="search"
						name="text"
						class="field !min-h-10 !pl-9"
						aria-label={t.nav.search}
						placeholder={t.nav.search}
					/>
				</form>
			{/if}
		</div>
		<div class="mb-3 border-b border-[#b7cbd2] pb-3">
			{@render entry(resolve('tasks'), 'approval', t.nav.tasks, tasks)}
			{@render entry(resolve('notifications'), 'bell', t.nav.notifications, unread)}
		</div>
		<div class="min-h-0 flex-1 overflow-y-auto pb-4">
			<FolderTree nodes={tree} {current} onrefile={refile} onfile={fileInto} />

			<div class="mt-3">
				{@render entry(resolve('unfiled'), 'tray', t.nav.unfiled)}
			</div>
		</div>

		<div class="border-t border-[#b7cbd2] pt-3">
			{@render entry(resolve('flows'), 'flow', t.nav.flows)}
			{#if data.me.administrator}
				{@render entry(resolve('connections'), 'plug', t.nav.connections)}
				{@render entry(resolve('types'), 'form', t.nav.types)}
				{@render entry(resolve('users'), 'people', t.nav.users)}
				{@render entry(resolve('operations'), 'pulse', t.nav.operations)}
			{/if}
			{@render entry(resolve('account'), 'person', data.me.display_name)}
			<button class="link min-h-10 px-2.5" onclick={signOut}>{t.signIn.signOut}</button>
		</div>
	</nav>

	<main id="content" tabindex="-1" class="flex min-w-0 flex-1 flex-col outline-none">
		{@render children()}
	</main>
</div>

{#if unfit}
	{const { document, folder } = $derived(unfit)}
	<DocumentDialog
		{document}
		folders={data.folders}
		types={data.types}
		target={folder.path}
		onclose={() => (unfit = undefined)}
		ondone={() => moved(document.title, folder)}
	/>
{/if}

{#if filing.sending && page.data.folderPath !== filing.folder}
	<p class="fixed right-4 bottom-20 rounded-md bg-ink px-4 py-3 text-white">
		{t.filing.sending}: {filing.folder === null ? t.nav.unfiled : folderName(filing.folder)}
	</p>
{/if}

<div
	aria-live="polite"
	class="pointer-events-none fixed right-4 bottom-4 left-4 z-30 flex justify-end"
>
	{#if notice.text}
		<div
			class="pointer-events-auto flex max-w-lg items-center gap-2 rounded-md py-1 pr-1 pl-4 text-white {notice.problem
				? 'bg-alarm'
				: 'bg-ink'}"
		>
			{notice.text}
			<button
				class="inline-flex size-11 shrink-0 items-center justify-center"
				aria-label={t.close}
				onclick={() => notice.clear()}
			>
				<Icon name="close" />
			</button>
		</div>
	{/if}
</div>
