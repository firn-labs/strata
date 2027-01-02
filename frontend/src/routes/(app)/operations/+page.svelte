<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.ts';
	import Icon from '#lib/components/Icon.svelte';
	import { formatSize } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { concerns } from '#lib/operations.ts';

	let { data } = $props();
	const t = $derived(i18n.t.operations);
	const shown = $derived(data.state);
	const backups = $derived(shown.backups);
	const found = $derived(concerns(shown, data.engine));
	const size = (bytes: number) => formatSize(bytes, i18n.locale);
	const number = (n: number) => new Intl.NumberFormat(i18n.locale).format(n);

	let busy = $state(false);
	async function retry(what: () => Promise<{ retried: number }>) {
		busy = true;
		try {
			await what();
			notice.show(t.retrying);
			await invalidate('strata:operations');
		} catch (error) {
			notice.show(i18n.error(error), true);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

{#snippet row(name: string, value: string, hint = '')}
	<div class="grid gap-x-6 border-b border-line py-2.5 sm:grid-cols-[14rem_1fr]">
		<dt class="text-muted">{name}</dt>
		<dd class="min-w-0 break-words">
			{value}
			{#if hint}<span class="hint block">{hint}</span>{/if}
		</dd>
	</div>
{/snippet}

<div class="flex max-w-4xl flex-col gap-8 px-4 py-6 md:px-9 md:py-7">
	<header class="flex flex-wrap items-center justify-between gap-4">
		<h1>{t.title}</h1>
		<button class="btn" onclick={() => invalidate('strata:operations')}>{t.refresh}</button>
	</header>

	{#if found.length}
		<section aria-labelledby="attention" class="rounded-md bg-amber-pale px-4 py-3">
			<h2 id="attention" class="flex items-center gap-2">
				<span class="text-amber"><Icon name="warning" /></span>{t.attention}
			</h2>
			<ul class="mt-2 flex list-disc flex-col gap-1 pl-7">
				{#each found as concern (concern)}<li>{t.concerns[concern]}</li>{/each}
			</ul>
		</section>
	{:else}
		<p class="flex items-center gap-2">
			<span class="text-glacier"><Icon name="approval" /></span>{t.allWell}
		</p>
	{/if}

	<section aria-labelledby="backups">
		<h2 id="backups">{t.backups}</h2>
		<dl class="mt-2">
			{#if backups?.last}
				{const last = $derived(backups.last)}
				{@render row(
					t.lastBackup,
					i18n.moment(last.created_at),
					`${last.name}, ${t.documents(last.documents)}, ${size(last.bytes)}`
				)}
			{:else}
				{@render row(t.lastBackup, t.never)}
			{/if}
			{#if backups?.failure}
				{@render row(t.failure, i18n.moment(backups.failure.at), backups.failure.reason)}
			{/if}
			{#if backups?.schedule}
				{const { at, time_zone, keep } = $derived(backups.schedule)}
				{@render row(t.schedule, t.daily(at, time_zone), t.keep(keep))}
			{:else}
				{@render row(t.schedule, t.noSchedule, t.noScheduleHint)}
			{/if}
			{#if backups}
				{@render row(t.stored, number(backups.count), backups.directory)}
			{/if}
		</dl>
		<p class="hint mt-2 max-w-prose">{t.keyHint}</p>
	</section>

	<section aria-labelledby="work">
		<h2 id="work">{t.work}</h2>
		<dl class="mt-2">
			{@render row(
				t.texts,
				t.workState(shown.texts.waiting, shown.texts.failed),
				shown.texts.recognition ? '' : t.noRecognition
			)}
			{@render row(
				t.mails,
				shown.mails.configured || shown.mails.failed
					? t.workState(shown.mails.waiting, shown.mails.failed)
					: t.noMails
			)}
			{@render row(t.retention, t.expired(shown.retention.expired), t.retentionHint)}
		</dl>
		<div class="mt-3 flex flex-wrap gap-3 empty:hidden">
			{#if shown.texts.failed}
				<button class="btn" disabled={busy} onclick={() => retry(api.retryTexts)}>
					{t.retryTexts}
				</button>
			{/if}
			{#if shown.mails.failed && shown.mails.configured}
				<button class="btn" disabled={busy} onclick={() => retry(api.retryMails)}>
					{t.retryMails}
				</button>
			{/if}
		</div>
	</section>

	{#if data.textless.documents.length || data.textless.others}
		<section aria-labelledby="textless">
			<h2 id="textless">{t.textless}</h2>
			<p class="mt-1 max-w-prose text-muted">{t.textlessHint}</p>
			{#if data.textless.documents.length}
				<table class="mt-2 table">
					<thead>
						<tr>
							<th scope="col">{t.document}</th>
							<th scope="col">{t.reason}</th>
						</tr>
					</thead>
					<tbody>
						{#each data.textless.documents as { id, title, text } (id)}
							<tr>
								<th scope="row">
									<a class="link break-words" href={resolve('/(app)/documents/[id]', { id })}>
										{title}
									</a>
								</th>
								<td>{t.reasons[text]}</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{/if}
			{#if data.textless.others}
				<p class="mt-2 text-muted">{t.others(data.textless.others)}</p>
			{/if}
		</section>
	{/if}

	<section aria-labelledby="storage">
		<h2 id="storage">{t.storage}</h2>
		<dl class="mt-2">
			{@render row(t.documentCount, number(shown.documents))}
			{#each shown.storage as { name, files, bytes, free, available } (name)}
				{@render row(
					t.files(name),
					available ? t.used(number(files), size(bytes)) : t.unavailable,
					free === null ? '' : t.free(size(free))
				)}
			{/each}
			{@render row(t.database, size(shown.database.bytes), `PostgreSQL ${shown.database.version}`)}
		</dl>
	</section>

	<section aria-labelledby="version">
		<h2 id="version">{t.version}</h2>
		<dl class="mt-2">
			{@render row(t.server, shown.version)}
			{@render row(t.engine, data.engine ?? t.noEngine)}
		</dl>
		<p class="hint mt-2 max-w-prose">{t.upgradeHint}</p>
	</section>
</div>
