<script lang="ts">
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		/** Do what this step offers; failures are shown. */
		submit: () => Promise<void>;
		/** Go on to the next step. */
		next: () => Promise<void>;
		/** What a status means in this step. */
		errors?: Partial<Record<number, string>>;
		children: Snippet;
	}
	let { submit, next, errors = {}, children }: Props = $props();
	const t = $derived(i18n.t.setup);

	let busy = $state(false);
	let failure = $state<unknown>();

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		failure = undefined;
		try {
			await submit();
			await next();
		} catch (error) {
			failure = error;
		} finally {
			busy = false;
		}
	}
</script>

<form {onsubmit} class="flex flex-col gap-5">
	{@render children()}
	{#if failure}
		<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
			{i18n.error(failure, errors)}
		</p>
	{/if}
	<div class="flex flex-wrap gap-3">
		<button class="btn btn-primary" disabled={busy}>{t.next}</button>
		<button type="button" class="btn" disabled={busy} onclick={next}>{t.skip}</button>
	</div>
</form>
