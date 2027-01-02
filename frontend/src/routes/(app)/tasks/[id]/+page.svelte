<script lang="ts">
	import { goto, invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { ApiError } from '#lib/api.ts';
	import Icon from '#lib/components/Icon.svelte';
	import Preview from '#lib/components/Preview.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { inbox } from '#lib/inbox.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { workflow, type Decision } from '#lib/workflow.ts';

	let { data } = $props();
	const t = $derived(i18n.t.tasks);
	const task = $derived(data.task);
	const doc = $derived(data.document);
	const fields = $derived(data.types.find(({ name }) => name === doc?.doc_type)?.fields ?? []);

	let comment = $state('');
	let busy = $state(false);
	let failure = $state('');

	async function decide(decision: Decision) {
		busy = true;
		failure = '';
		try {
			await workflow.decide(task.id, decision, comment.trim());
			notice.show(t[decision]);
			await goto(resolve('tasks'));
		} catch (error) {
			failure = i18n.error(error, { 409: t.tooLate });
			// Show what became of it.
			if (error instanceof ApiError && error.status === 409) await invalidate('strata:tasks');
			inbox.refresh();
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{doc?.title ?? task.flow_name} – Strata</title></svelte:head>

<header class="flex items-center gap-3 border-b border-line px-4 py-4 md:px-7">
	<a
		class="btn-icon bg-ice"
		href={resolve('tasks')}
		aria-label={i18n.t.document.back(i18n.t.tasks.title)}
	>
		<Icon name="back" size={20} />
	</a>
	<div class="min-w-0">
		<p class="text-sm text-muted">{t.from(task.flow_name)}</p>
		<h1 class="text-2xl break-words">{doc?.title ?? task.flow_name}</h1>
	</div>
</header>

<div
	class="flex flex-1 flex-col-reverse gap-7 bg-frost px-4 py-6 md:px-7 lg:grid lg:grid-cols-[minmax(0,1fr)_22rem] lg:content-start"
>
	<section aria-labelledby="preview" class="mx-auto w-full max-w-3xl">
		<h2 id="preview" class="sr-only">{i18n.t.preview.label}</h2>
		{#if doc}
			<Preview
				id={doc.id}
				title={doc.title}
				version={doc.version}
				contentType={doc.content?.content_type ?? ''}
				size={doc.content?.size ?? 0}
			/>
		{:else}
			<p class="rounded-lg bg-white px-6 py-12 text-center">
				{task.document ? t.noAccess : t.noDocument}
			</p>
		{/if}
	</section>

	<div class="flex flex-col gap-5 self-start max-lg:w-full lg:sticky lg:top-6">
		<section aria-labelledby="question" class="flex flex-col gap-4 rounded-lg bg-white p-5">
			<h2 id="question" class="text-xl break-words whitespace-pre-line">
				{task.instructions || t.question}
			</h2>
			{#if task.closed_at}
				{#if task.decision && task.decided_by}
					<p>
						{t.closed[task.decision](data.nameOf(task.decided_by), i18n.moment(task.closed_at))}
					</p>
					{#if task.comment}<p class="whitespace-pre-line">{task.comment}</p>{/if}
				{:else}
					<p>{t.closed.canceled}</p>
				{/if}
			{:else}
				{#if task.due_at}
					<p class={task.overdue ? 'font-semibold text-alarm' : 'text-muted'}>
						{task.overdue ? t.overdue(i18n.date(task.due_at)) : t.due(i18n.date(task.due_at))}
					</p>
				{/if}
				<label class="label">
					<span>{t.comment} <span class="hint">({i18n.t.optional})</span></span>
					<textarea class="field py-2" rows="3" maxlength="2000" bind:value={comment}></textarea>
					<span class="hint">{t.commentHint}</span>
				</label>
				<div class="flex gap-2.5">
					<button class="btn btn-primary flex-1" disabled={busy} onclick={() => decide('approved')}>
						{t.approve}
					</button>
					<button class="btn flex-1" disabled={busy} onclick={() => decide('rejected')}>
						{t.reject}
					</button>
				</div>
			{/if}
			{#if failure}
				<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">{failure}</p>
			{/if}
		</section>

		{#if doc}
			<section aria-labelledby="details" class="flex flex-col gap-3 px-1">
				<h2 id="details">{i18n.t.document.details}</h2>
				<dl class="grid grid-cols-[max-content_minmax(0,1fr)] gap-x-4 gap-y-1.5">
					{#if doc.doc_type}
						<dt class="text-muted">{i18n.t.document.type}</dt>
						<dd class="break-words">{doc.doc_type}</dd>
					{/if}
					<dt class="text-muted">{i18n.t.document.owner}</dt>
					<dd class="break-words">{data.nameOf(doc.owner)}</dd>
					{#each fields as { key, label, kind } (key)}
						{#if doc.metadata[key]}
							<dt class="text-muted">{label}</dt>
							<dd class="break-words">{i18n.value(kind, doc.metadata[key])}</dd>
						{/if}
					{/each}
				</dl>
				<a class="link self-start" href={resolve('/(app)/documents/[id]', { id: doc.id })}>
					{t.toDocument}
				</a>
			</section>
		{/if}
	</div>
</div>
