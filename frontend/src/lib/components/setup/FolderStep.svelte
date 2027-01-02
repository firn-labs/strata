<script lang="ts">
	import { api, type Directory, type Folder, type Identity, type Trustee } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import StepForm from './StepForm.svelte';

	interface Props {
		me: Identity;
		directory: Directory;
		folders: Folder[];
		next: () => Promise<void>;
	}
	let { me, directory, folders, next }: Props = $props();
	const t = $derived(i18n.t.setup);

	const id = $props.id();
	let name = $state('');
	// svelte-ignore state_referenced_locally (only the first suggestion)
	let who = $state(directory.groups.length ? `group:${directory.groups[0]}` : 'me');
	let created = $state<{ id: string; name: string }>();

	const choices = $derived([
		{ value: 'me', label: t.onlyMe },
		...directory.groups.map((group) => ({ value: `group:${group}`, label: group })),
		{ value: 'anyone', label: i18n.t.access.anyone }
	]);

	async function submit() {
		if (created?.name !== name) {
			created = { id: (await api.createFolder(`/${name.trim()}`)).id, name };
		}
		const others: Trustee[] =
			who === 'me' ? [] : who === 'anyone' ? ['anyone'] : [{ group: who.slice('group:'.length) }];
		await api.setFolderAccess(created.id, {
			view: [],
			edit: others,
			manage: [{ user: me.user }]
		});
	}
</script>

<StepForm {submit} {next} errors={{ 409: i18n.t.folder.exists }}>
	<label class="label">
		{i18n.t.folder.name}
		<input
			class="field"
			bind:value={name}
			placeholder={t.folderExample}
			autocomplete="off"
			pattern="[^\/]*[^\/\s][^\/]*"
			title={i18n.t.folder.nameInvalid}
			required
		/>
		{#if folders.length}
			<span class="hint">
				{t.foldersExist(folders.map(({ path }) => path.slice(1)).join(', '))}
			</span>
		{/if}
	</label>
	<fieldset>
		<legend class="mb-1 font-medium">{t.whoWorks}</legend>
		{#each choices as { value, label } (value)}
			<label class="flex min-h-9 items-center gap-2.5">
				<input type="radio" class="check" name="{id}-who" {value} bind:group={who} />
				{label}
			</label>
		{/each}
		<p class="hint mt-1">{t.whoHint}</p>
	</fieldset>
</StepForm>
