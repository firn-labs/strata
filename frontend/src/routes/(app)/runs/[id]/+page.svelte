<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import Dialog from '#lib/components/Dialog.svelte';
	import { iconOf } from '#lib/components/flows/look.ts';
	import RunMark from '#lib/components/flows/RunMark.svelte';
	import Icon from '#lib/components/Icon.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { describe, isOver, outcome, people, reason } from '#lib/words.ts';
	import { workflow } from '#lib/workflow.ts';

	let { data } = $props();
	const t = $derived(i18n.t.runs);
	const run = $derived(data.run);
	const over = $derived(isOver(run));
	const time = (at: string) =>
		new Intl.DateTimeFormat(i18n.locale, { timeStyle: 'short' }).format(new Date(at));

	let canceling = $state(false);

	// Keep up with what happens.
	$effect(() => {
		if (over) return;
		const timer = setInterval(() => {
			if (!document.hidden) invalidate('strata:run');
		}, 3000);
		return () => clearInterval(timer);
	});
</script>

<svelte:head><title>{t.runTitle(i18n.moment(run.started_at))} – Strata</title></svelte:head>

<div class="flex max-w-4xl flex-col gap-6 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-start justify-between gap-4">
		<div>
			<a class="link" href={resolve('/(app)/flows/[id]/runs', { id: run.flow })}>
				{data.flow.name}: {t.back}
			</a>
			<h1 class="mt-1">{t.runTitle(i18n.moment(run.started_at))}</h1>
		</div>
		{#if !over && data.flow.level === 'edit'}
			<button class="btn" onclick={() => (canceling = true)}>{t.cancel}</button>
		{/if}
	</header>

	<dl class="flex flex-wrap gap-x-10 gap-y-3">
		<div>
			<dt class="hint">{t.column.state}</dt>
			<dd aria-live="polite"><RunMark status={run.status} /></dd>
		</div>
		<div>
			<dt class="hint">{t.document}</dt>
			<dd>
				{#if data.document}
					<a class="link" href={resolve('/(app)/documents/[id]', { id: data.document.id })}>
						{data.document.title}
					</a>
				{:else}
					<span class="text-muted">{run.withheld || run.document ? '–' : t.noDocument}</span>
				{/if}
			</dd>
		</div>
		<div>
			<dt class="hint">{t.column.by}</dt>
			<dd>{run.triggered_by ? data.nameOf(run.triggered_by) : t.schedule}</dd>
		</div>
		{#if run.responsible}
			<div>
				<dt class="hint">{t.rights}</dt>
				<dd>{data.nameOf(run.responsible)}</dd>
			</div>
		{/if}
	</dl>
	{#if run.withheld}<p class="rounded-md bg-frost px-4 py-3">{t.withheld}</p>{/if}

	<section aria-labelledby="steps" class="flex flex-col gap-3">
		<h2 id="steps">{t.steps}</h2>
		<ol class="flex flex-col pl-4">
			{#each run.trace as step (step.seq)}
				{const node = $derived(describe(step as Parameters<typeof describe>[0], data))}
				{const result = $derived(outcome(step, data))}
				{const failed = $derived(step.outcome.result === 'failed')}
				<li class="flex gap-3.5 border-l-2 border-line pb-5 pl-5 last:pb-0">
					<span
						class="-ml-[2.35rem] flex size-8 shrink-0 items-center justify-center rounded-full {failed
							? 'bg-alarm text-white'
							: 'bg-ice text-glacier'}"
					>
						<Icon name={iconOf(step as Parameters<typeof iconOf>[0])} size={16} />
					</span>
					<div class="min-w-0 flex-1">
						<div class="flex flex-wrap items-baseline justify-between gap-x-4">
							<h3 class="font-semibold">{node.title}</h3>
							<time class="text-sm text-muted" datetime={step.finished_at}>
								{time(step.finished_at)}
							</time>
						</div>
						{#if node.text}<p class="break-words text-muted">{node.text}</p>{/if}
						<p class="font-medium {failed ? 'text-alarm' : ''}">{result.text}</p>
						{#if result.more && !(failed && run.withheld)}
							<p class="break-words whitespace-pre-line">{result.more}</p>
						{/if}
					</div>
				</li>
			{/each}
		</ol>
		{#if run.status === 'waiting'}
			<p class="rounded-md bg-amber-pale px-4 py-3">
				{t.waiting(people(run.waiting_for, data), run.waiting_for.length)}
			</p>
		{:else if run.status === 'running' && run.attempts && run.next_at}
			<div class="rounded-md bg-amber-pale px-4 py-3">
				<p>{t.retry(run.attempts, time(run.next_at))}</p>
				{#if run.last_error}<p class="break-words">{reason(run.last_error, data)}</p>{/if}
			</div>
		{:else if run.status === 'running'}
			<p class="text-muted">{t.next}</p>
		{/if}
	</section>
</div>

{#if canceling}
	<Dialog
		title={t.cancel}
		action={t.cancel}
		danger
		submit={async () => {
			await workflow.cancelRun(run.id);
			await invalidate('strata:run');
		}}
		onclose={() => (canceling = false)}
	>
		<p>{t.cancelText}</p>
	</Dialog>
{/if}
