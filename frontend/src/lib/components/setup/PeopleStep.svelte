<script lang="ts">
	import { api, type Directory, type Identity } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { userNameFrom } from '#lib/setup.ts';
	import StepForm from './StepForm.svelte';

	interface Props {
		me: Identity;
		directory: Directory;
		next: () => Promise<void>;
	}
	let { me, directory, next }: Props = $props();
	const t = $derived(i18n.t.setup);

	interface Person {
		displayName: string;
		/** Suggested from the name until somebody changes it. */
		name?: string;
		password: string;
	}
	let group = $state('');
	let withMe = $state(true);
	let people = $state<Person[]>([]);

	const nameOf = (person: Person) => person.name ?? userNameFrom(person.displayName);

	// What exists already, so that trying again after a mistake goes on from there.
	// svelte-ignore state_referenced_locally (what it was when the step began)
	const existing = { groups: new Set(directory.groups), users: new Set<string>() };

	async function submit() {
		const team = group.trim();
		if (team && !existing.groups.has(team)) {
			await api.createGroup(team);
			existing.groups.add(team);
		}
		if (team && withMe) await api.setMember(team, me.user, true);
		for (const person of people) {
			const name = nameOf(person);
			if (!existing.users.has(name)) {
				await api.createUser({
					name,
					display_name: person.displayName.trim(),
					password: person.password,
					administrator: false
				});
				existing.users.add(name);
			}
			if (team) await api.setMember(team, name, true);
		}
	}
</script>

<StepForm {submit} {next} errors={{ 409: t.nameTaken }}>
	<label class="label">
		<span>{t.group} <span class="hint">({i18n.t.optional})</span></span>
		<input class="field" bind:value={group} autocomplete="off" maxlength="100" />
		<span class="hint">{t.groupHint}</span>
	</label>
	{#if group.trim()}
		<label class="flex min-h-9 items-center gap-2.5">
			<input type="checkbox" class="check" bind:checked={withMe} />
			{t.withMe}
		</label>
	{/if}
	{#each people as person, i (person)}
		<fieldset class="flex flex-col gap-4 border-t border-line pt-4">
			<legend class="float-left mb-3 w-full font-semibold">{t.person(i + 1)}</legend>
			<label class="label">
				{t.theirName}
				<!-- svelte-ignore a11y_autofocus (it was just added to be filled in) -->
				<input
					class="field"
					bind:value={person.displayName}
					autocomplete="off"
					maxlength="200"
					required
					autofocus
				/>
			</label>
			<label class="label">
				{t.name}
				<input
					class="field"
					bind:value={() => nameOf(person), (name) => (person.name = name)}
					autocomplete="off"
					autocapitalize="none"
					pattern="[a-z0-9._@\-]+"
					maxlength="64"
					required
				/>
				<span class="hint">{t.nameHint}</span>
			</label>
			<label class="label">
				{t.theirPassword}
				<input
					class="field"
					type="password"
					bind:value={person.password}
					autocomplete="new-password"
					minlength="12"
					required
				/>
				<span class="hint">{t.theirPasswordHint}</span>
			</label>
			<button type="button" class="btn self-start" onclick={() => people.splice(i, 1)}>
				{t.removePerson(i + 1)}
			</button>
		</fieldset>
	{/each}
	<button
		type="button"
		class="btn self-start"
		onclick={() => people.push({ displayName: '', password: '' })}
	>
		{t.addPerson}
	</button>
</StepForm>
