<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { api } from '#lib/api.ts';
	import Gate from '#lib/components/Gate.svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { localPath } from '#lib/navigation.ts';

	let { data } = $props();
	const t = $derived(i18n.t.signIn);

	let name = $state('');
	let password = $state('');
	let busy = $state(false);
	let failure = $state<unknown>();

	const problem = $derived(
		failure
			? i18n.error(failure, { 401: t.wrong, 429: t.blocked })
			: data.ssoFailed
				? t.ssoFailed
				: ''
	);

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		failure = undefined;
		try {
			await api.signIn(name, password);
			const next = localPath(page.url.searchParams.get('next'));
			// eslint-disable-next-line svelte/no-navigation-without-resolve -- an address of ours
			await goto(next, { refreshAll: true }).catch(() =>
				// No page has that address.
				goto(resolve('/(app)'), { refreshAll: true })
			);
		} catch (error) {
			failure = error;
			password = '';
		} finally {
			busy = false;
		}
	}
</script>

<Gate title={t.title} intro={location.host}>
	{#if problem}<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
			{problem}
		</p>{/if}
	<form {onsubmit} class="flex flex-col gap-4">
		<label class="label">
			{t.name}
			<input
				class="field"
				bind:value={name}
				autocomplete="username"
				autocapitalize="none"
				required
			/>
		</label>
		<label class="label">
			{t.password}
			<input
				class="field"
				type="password"
				bind:value={password}
				autocomplete="current-password"
				required
			/>
		</label>
		<button class="btn btn-primary" disabled={busy}>{t.submit}</button>
	</form>
	{#if data.sso}
		<div class="flex border-t border-line pt-5">
			<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- the API, not a page -->
			<a class="btn flex-1" href="/api/auth/sso" data-sveltekit-reload>{t.sso}</a>
		</div>
	{/if}
	<p class="hint">{t.forgotten}</p>
</Gate>
