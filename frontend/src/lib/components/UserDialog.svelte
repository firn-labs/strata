<script lang="ts">
	import { api, type Group, type User } from '#lib/api.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		/** The account to change; without one, a new one is created. */
		user?: User;
		groups: Group[];
		/** Whether an identity provider is connected. */
		sso: boolean;
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { user, groups, sso, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t.users);

	// svelte-ignore state_referenced_locally (the dialog edits what it was opened with)
	const before = user;
	// svelte-ignore state_referenced_locally
	const memberships = groups.map((group) => {
		const own = group.members.filter((member) => member.user === before?.name);
		return {
			name: group.name,
			fromSso: own.some((m) => m.from_sso),
			was: own.some((m) => !m.from_sso)
		};
	});

	let name = $state(before?.name ?? '');
	let displayName = $state(before?.display_name ?? '');
	let email = $state(before?.email ?? '');
	let password = $state('');
	let administrator = $state(before?.administrator ?? false);
	let disabled = $state(before?.disabled ?? false);
	let subject = $state(before?.sso_subject ?? '');
	let chosen = $state(memberships.filter(({ was }) => was).map((m) => m.name));

	/** Set once the account exists, should adding it to a group fail. */
	let created = false;

	async function submit() {
		const changes = {
			display_name: displayName.trim() || undefined,
			password: password || undefined,
			administrator,
			// Empty removes an address, but a new account starts without one.
			email: before ? email.trim() : email.trim() || undefined,
			sso_subject:
				subject.trim() && subject.trim() !== before?.sso_subject ? subject.trim() : undefined
		};
		try {
			if (before) {
				await api.updateUser(before.name, { ...changes, disabled });
			} else if (!created) {
				await api.createUser({ name, ...changes });
				created = true;
			}
			for (const group of memberships) {
				const member = chosen.includes(group.name);
				if (member !== group.was) {
					await api.setMember(group.name, name, member);
					group.was = member;
				}
			}
		} finally {
			await ondone();
		}
	}
</script>

<Dialog
	title={before ? t.editTitle(before.display_name) : t.create}
	action={before ? i18n.t.save : t.create}
	errors={{ 409: before ? t.lastAdministrator : t.exists }}
	{submit}
	{onclose}
>
	{#if !before}
		<label class="label">
			{t.name}
			<input
				class="field"
				bind:value={name}
				autocomplete="off"
				autocapitalize="none"
				pattern="[a-z0-9._@\-]+"
				maxlength="64"
				required
			/>
			<span class="hint">{i18n.t.setup.nameHint}</span>
		</label>
	{/if}
	<label class="label">
		{t.displayName}
		<input
			class="field"
			bind:value={displayName}
			autocomplete="off"
			maxlength="200"
			required={!!before}
		/>
	</label>
	<label class="label">
		<span>{t.email} <span class="hint">({i18n.t.optional})</span></span>
		<input class="field" type="email" bind:value={email} autocomplete="off" maxlength="254" />
		<span class="hint">{t.emailHint}</span>
	</label>
	<label class="label">
		{before ? t.newPassword : t.password}
		<input
			class="field"
			type="password"
			bind:value={password}
			autocomplete="new-password"
			minlength="12"
			required={!before && !sso}
		/>
		<span class="hint">
			{i18n.t.setup.passwordHint}.
			{#if before}{t.newPasswordHint}{/if}
		</span>
	</label>
	{#if sso}
		<label class="label">
			<span>{t.ssoSubject} <span class="hint">({i18n.t.optional})</span></span>
			<input class="field" bind:value={subject} autocomplete="off" />
			<span class="hint">{t.ssoHint}</span>
		</label>
	{/if}
	{#if memberships.length}
		<fieldset>
			<legend class="mb-1 font-medium">{t.groups}</legend>
			{#each memberships as { name, fromSso } (name)}
				<label class="flex min-h-9 items-center gap-2.5">
					<input type="checkbox" class="check" value={name} bind:group={chosen} />
					<span>
						{name}
						{#if fromSso}<span class="hint">({t.fromSso})</span>{/if}
					</span>
				</label>
			{/each}
		</fieldset>
	{/if}
	<div>
		<label class="flex min-h-9 items-center gap-2.5">
			<input type="checkbox" class="check" bind:checked={administrator} />
			{t.administratorField}
		</label>
		{#if before}
			<label class="flex min-h-9 items-center gap-2.5">
				<input type="checkbox" class="check" bind:checked={disabled} />
				{t.disabledField}
			</label>
		{/if}
	</div>
</Dialog>
