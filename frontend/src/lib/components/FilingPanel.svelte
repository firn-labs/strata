<script lang="ts">
	import { invalidate } from '$app/navigation';
	import { page } from '$app/state';
	import type { Document, DocumentType, Folder } from '#lib/api.ts';
	import { filing, type FilingItem } from '#lib/filing.svelte.ts';
	import { extensionOf, contentTypeOf, formatSize } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';
	import { typesFor } from '#lib/types.ts';
	import FieldInputs from './FieldInputs.svelte';

	interface Props {
		title: string;
		documents: Document[];
	}
	let { title, documents }: Props = $props();
	const t = $derived(i18n.t);

	let picker: HTMLInputElement;
	let putInUse = $state(false);

	const accepted = $derived(
		(page.data.folders as Folder[]).find(({ path }) => path === filing.folder)?.doc_types ?? []
	);
	const types = $derived(typesFor(page.data.types as DocumentType[], accepted));
	/** What the folder leaves no choice about needs no decision. */
	const typeOf = (item: FilingItem) => item.type ?? (accepted.length === 1 ? accepted[0] : '');
	const fieldsOf = (item: FilingItem) =>
		types.find(({ name }) => name === typeOf(item))?.fields ?? [];

	/** Files dropped together are mostly of the same type. */
	function choose(item: FilingItem, type: string) {
		item.type = type;
		for (const other of filing.items) other.type ??= type;
	}

	const complete = $derived(filing.items.every((item) => item.title.trim()));
	const retrying = $derived(filing.items.every(({ state }) => state === 'failed'));

	function existing(item: FilingItem): Document | undefined {
		const wanted = item.title.trim().toLowerCase();
		// Archived documents take no new versions.
		return documents.find(
			(d) =>
				d.id !== item.created &&
				d.title.toLowerCase() === wanted &&
				(d.status === 'draft' || d.status === 'in_use')
		);
	}

	async function submit(event: SubmitEvent) {
		event.preventDefault();
		for (const item of filing.items) {
			const known = fieldsOf(item).map(({ key }) => key);
			item.type = typeOf(item);
			item.metadata = Object.fromEntries(
				Object.entries(item.metadata).filter(([key]) => known.includes(key))
			);
		}
		const done = await filing.submit(existing, putInUse);
		if (done) notice.show(t.filing.done(done));
		await invalidate('strata:documents');
	}
</script>

<form
	onsubmit={submit}
	aria-label={t.filing.title(title)}
	class="flex flex-col gap-4 rounded-lg bg-frost p-4 md:p-6"
>
	<div
		class="flex flex-wrap items-center justify-center gap-3 rounded-lg border-2 border-dashed border-glacier bg-white p-5 text-center"
	>
		<span class="max-sm:hidden">{t.filing.more}</span>
		<button type="button" class="btn" disabled={filing.sending} onclick={() => picker.click()}>
			{t.filing.choose}
		</button>
		<input
			bind:this={picker}
			type="file"
			multiple
			hidden
			onchange={() => {
				filing.add([...(picker.files ?? [])]);
				picker.value = '';
			}}
		/>
	</div>
	{#if filing.skippedFolders}<p role="alert" class="text-amber">{t.filing.noFolders}</p>{/if}

	{#if filing.items.length}
		<ul>
			{#each filing.items as item, i (item)}
				{const match = $derived(existing(item))}
				{const isNew = $derived(!match || item.separate)}
				<li class="flex flex-wrap items-start gap-x-5 gap-y-3 border-b border-line py-3.5">
					<label class="flex min-w-60 flex-1 flex-col gap-1 text-sm text-muted">
						<span class="break-all">{item.file.name}</span>
						<input
							class="field text-base"
							aria-label="{t.filing.documentTitle}: {item.file.name}"
							bind:value={item.title}
							disabled={filing.sending}
							required
						/>
					</label>
					<div class="min-w-60 flex-1 pt-1">
						{#if item.state === 'sending'}
							<label class="text-sm text-muted">
								{t.filing.sending}, {Math.round(item.progress * 100)} %
								<progress class="progress" value={item.progress}></progress>
							</label>
						{:else if item.state === 'done'}
							<p class="font-semibold text-glacier">{t.filing.filed}</p>
						{:else}
							{#if item.state === 'failed'}
								<p role="alert" class="text-alarm">
									<strong>{t.filing.failed}</strong>
									{i18n.error(item.failure, { 409: t.document.locked })}
								</p>
							{/if}
							{#if match}
								<fieldset>
									<legend class="font-semibold">{t.filing.exists}</legend>
									{#each [false, true] as separate (separate)}
										<label class="mt-1.5 flex items-center gap-2">
											<input
												type="radio"
												class="check"
												name="exists-{i}"
												value={separate}
												bind:group={item.separate}
											/>
											{separate ? t.filing.asNew : t.filing.asVersion((match.version ?? 0) + 1)}
										</label>
									{/each}
								</fieldset>
							{:else if item.state === 'ready'}
								<p class="font-semibold text-glacier">{t.filing.ready}</p>
								<p class="hint">
									{[
										extensionOf(contentTypeOf(item.file)).toUpperCase(),
										formatSize(item.file.size, i18n.locale)
									]
										.filter(Boolean)
										.join(', ')}
								</p>
							{/if}
						{/if}
					</div>
					{#if !filing.sending}
						<button
							type="button"
							class="btn mt-6"
							aria-label="{t.remove}: {item.file.name}"
							onclick={() => filing.items.splice(i, 1)}
						>
							{t.remove}
						</button>
					{/if}
					{#if isNew && types.length && item.state !== 'done'}
						<div class="grid w-full gap-3 sm:grid-cols-2 xl:grid-cols-3">
							<label class="label">
								{t.document.type}
								<select
									class="field"
									bind:value={() => typeOf(item), (type) => choose(item, type)}
									required={accepted.length > 0}
									disabled={filing.sending}
								>
									{#if accepted.length !== 1}
										<option value="">
											{accepted.length ? t.filing.chooseType : t.filing.noType}
										</option>
									{/if}
									{#each types as { name } (name)}<option value={name}>{name}</option>{/each}
								</select>
							</label>
							<FieldInputs
								fields={fieldsOf(item)}
								bind:values={item.metadata}
								complete={filing.folder !== null || putInUse}
								disabled={filing.sending}
							/>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	<div class="flex flex-wrap items-center justify-between gap-3">
		<label class="flex flex-wrap items-center gap-2.5">
			{t.filing.initialStatus}
			<select class="field !w-auto" bind:value={putInUse} disabled={filing.sending}>
				<option value={false}>{t.filing.draftHint}</option>
				<option value={true}>{t.status.in_use}</option>
			</select>
		</label>
		<div class="flex flex-wrap gap-2.5">
			<button type="button" class="btn" disabled={filing.sending} onclick={() => filing.close()}>
				{t.cancel}
			</button>
			<button
				class="btn btn-primary"
				disabled={!filing.items.length || !complete || filing.sending}
			>
				{filing.items.length && retrying ? t.filing.retry : t.filing.submit(filing.items.length)}
			</button>
		</div>
	</div>
</form>
