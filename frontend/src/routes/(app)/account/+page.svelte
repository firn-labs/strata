<script lang="ts">
	import { api } from '#lib/api.ts';
	import { i18n, type Locale } from '#lib/i18n/index.svelte.ts';
	import { notice } from '#lib/notice.svelte.ts';

	let { data } = $props();
	const t = $derived(i18n.t.account);

	let current = $state('');
	let next = $state('');
	let busy = $state(false);
	let failure = $state<unknown>();

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		failure = undefined;
		try {
			await api.changePassword(current, next);
			current = next = '';
			notice.show(t.done);
		} catch (error) {
			failure = error;
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>{t.title} – Strata</title></svelte:head>

<div class="flex max-w-md flex-col gap-7 px-4 py-6 md:px-9 md:py-7">
	<header>
		<h1>{t.title}</h1>
		<p class="mt-1.5 text-muted">{t.signedInAs(data.me.user)}</p>
	</header>

	<label class="label">
		{t.language}
		<select
			class="field"
			value={i18n.locale}
			onchange={(event) => i18n.choose(event.currentTarget.value as Locale)}
		>
			{#each i18n.choices as { locale, name } (locale)}<option value={locale}>{name}</option>{/each}
		</select>
	</label>

	<form {onsubmit} class="flex flex-col gap-4">
		<h2 class="text-xl">{t.password}</h2>
		{#if failure}
			<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
				{i18n.error(failure, { 401: t.wrong, 429: i18n.t.signIn.blocked })}
			</p>
		{/if}
		<label class="label">
			{t.current}
			<input
				class="field"
				type="password"
				bind:value={current}
				autocomplete="current-password"
				required
			/>
		</label>
		<label class="label">
			{t.next}
			<input
				class="field"
				type="password"
				bind:value={next}
				autocomplete="new-password"
				minlength="12"
				required
			/>
			<span class="hint">{i18n.t.setup.passwordHint}</span>
		</label>
		<p class="hint">{t.note}</p>
		<button class="btn btn-primary self-start" disabled={busy}>{t.submit}</button>
	</form>
</div>
