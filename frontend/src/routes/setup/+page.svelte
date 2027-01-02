<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api } from '#lib/api.ts';
	import Gate from '#lib/components/Gate.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { GUIDE_STEPS } from '#lib/setup.ts';

	const t = $derived(i18n.t.setup);

	let code = $state('');
	let name = $state('');
	let displayName = $state('');
	let password = $state('');
	let busy = $state(false);
	let failure = $state<unknown>();

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		failure = undefined;
		try {
			await api.setup({
				code: code.trim(),
				name,
				display_name: displayName.trim() || undefined,
				password
			});
			await goto(resolve('/setup/[step]', { step: GUIDE_STEPS[0] }), { refreshAll: true });
		} catch (error) {
			failure = error;
		} finally {
			busy = false;
		}
	}
</script>

<Gate title={t.title} intro={t.intro} progress={t.progress(1, GUIDE_STEPS.length + 1)}>
	{#if failure}
		<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
			{i18n.error(failure, { 403: t.wrongCode, 409: t.alreadyDone })}
		</p>
	{/if}
	<form {onsubmit} class="flex flex-col gap-4">
		<label class="label">
			{t.code}
			<input class="field" bind:value={code} autocomplete="off" required />
			<span class="hint">{t.codeHint}</span>
		</label>
		<label class="label">
			{t.displayName}
			<input class="field" bind:value={displayName} autocomplete="name" maxlength="200" />
		</label>
		<label class="label">
			{t.name}
			<input
				class="field"
				bind:value={name}
				autocomplete="username"
				autocapitalize="none"
				pattern="[a-z0-9._@\-]+"
				maxlength="64"
				required
			/>
			<span class="hint">{t.nameHint}</span>
		</label>
		<label class="label">
			{t.password}
			<input
				class="field"
				type="password"
				bind:value={password}
				autocomplete="new-password"
				minlength="12"
				required
			/>
			<span class="hint">{t.passwordHint}</span>
		</label>
		<button class="btn btn-primary" disabled={busy}>{t.submit}</button>
	</form>
</Gate>
