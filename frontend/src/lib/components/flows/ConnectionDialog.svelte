<script lang="ts">
	import { api, ApiError, type Connection, type Directory, type Trustee } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from '../Dialog.svelte';
	import TrusteePicker from './TrusteePicker.svelte';

	interface Props {
		/** The one to change; without it, a new one is set up. */
		connection?: Connection;
		/** Names that are in use. */
		taken: string[];
		directory: Directory;
		nameOf: (user: string) => string;
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { connection, taken, directory, nameOf, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.connections);

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = connection;
	let name = $state(before?.name ?? '');
	let url = $state(before?.url ?? '');
	let internal = $state(before?.private_network ?? false);
	let access = $state<Trustee[]>([...(before?.access ?? [])]);
	let stored = $state([...(before?.secrets ?? [])]);
	let added = $state<{ header: string; value: string }[]>([]);
	let removing = $state(false);

	const originOf = (url: string) => (URL.canParse(url) ? new URL(url).origin : '');
	/** The server forgets secrets that were meant for another host. */
	const moved = $derived(!!before?.secrets?.length && originOf(url) !== originOf(before.url));

	async function submit() {
		if (removing && before) {
			await api.deleteConnection(before.name);
			return ondone();
		}
		if (!before && taken.includes(name.trim())) throw new ApiError(409, '');
		const removed = (before?.secrets ?? []).filter((header) => !stored.includes(header));
		await api.setConnection(before?.name ?? name.trim(), {
			url: url.trim(),
			private_network: internal,
			access,
			secrets: {
				...(moved ? {} : Object.fromEntries(removed.map((header) => [header, null]))),
				...Object.fromEntries(added.map(({ header, value }) => [header.trim(), value]))
			}
		});
		await ondone();
	}
</script>

{#if removing && before}
	<Dialog title={t.remove} action={t.remove} danger {submit} onclose={() => onclose()}>
		<p>{t.removeText(before.name)}</p>
	</Dialog>
{:else}
	<Dialog
		title={before ? t.editTitle(before.name) : t.create}
		action={before ? i18n.t.save : t.create}
		errors={{ 409: t.exists }}
		{submit}
		onclose={() => !removing && onclose()}
	>
		{#if !before}
			<label class="label">
				{t.name}
				<input
					class="field"
					bind:value={name}
					autocapitalize="none"
					maxlength="64"
					pattern="[a-z0-9_\-]+"
					required
				/>
				<span class="hint">{t.nameHint}</span>
			</label>
		{/if}
		<label class="label">
			{t.url}
			<input class="field" type="url" bind:value={url} maxlength="2000" required />
			<span class="hint">{t.urlHint}</span>
		</label>
		<div>
			<label class="flex min-h-9 items-center gap-2.5">
				<input type="checkbox" class="check" bind:checked={internal} />
				{t.private}
			</label>
			<p class="hint">{t.privateHint}</p>
		</div>
		<TrusteePicker label={t.access} bind:value={access} {directory} {nameOf} />
		<fieldset class="flex flex-col gap-2">
			<legend class="mb-1 font-medium">{t.secrets}</legend>
			<p class="hint">{t.secretsHint}</p>
			{#if moved}
				<p class="rounded-md bg-amber-pale px-3 py-2">{t.moved}</p>
			{:else}
				{#each stored as header (header)}
					<div class="flex items-center justify-between gap-2 rounded-md bg-frost pl-3">
						<span class="min-w-0 break-words">
							{header} <span class="text-muted">({t.stored})</span>
						</span>
						<button
							type="button"
							class="link min-h-11 px-3"
							aria-label={i18n.t.access.removeName(header)}
							onclick={() => (stored = stored.filter((one) => one !== header))}
						>
							{i18n.t.remove}
						</button>
					</div>
				{/each}
			{/if}
			{#each added as secret, i (secret)}
				<div
					role="group"
					aria-label={secret.header || t.header}
					class="flex flex-wrap items-end gap-2 rounded-md bg-frost p-3"
				>
					<label class="label min-w-36 flex-1">
						{t.header}
						<input
							class="field"
							bind:value={secret.header}
							autocomplete="off"
							pattern="[A-Za-z0-9\-]+"
							maxlength="100"
							required
						/>
					</label>
					<label class="label min-w-36 flex-1">
						{t.value}
						<input
							class="field"
							type="password"
							bind:value={secret.value}
							autocomplete="new-password"
							maxlength="4000"
							required
						/>
					</label>
					<button type="button" class="btn" onclick={() => added.splice(i, 1)}>
						{i18n.t.remove}
					</button>
				</div>
			{/each}
			<button
				type="button"
				class="btn self-start"
				onclick={() => added.push({ header: '', value: '' })}
			>
				{t.addSecret}
			</button>
		</fieldset>
		{#snippet extra()}
			{#if before}
				<button type="button" class="btn text-alarm" onclick={() => (removing = true)}>
					{t.remove}
				</button>
			{/if}
		{/snippet}
	</Dialog>
{/if}
