<script lang="ts">
	import type { Snippet } from 'svelte';
	import { i18n } from '#lib/i18n/index.svelte.ts';

	interface Props {
		title: string;
		/** Label of the button that carries the dialog out. */
		action: string;
		danger?: boolean;
		disabled?: boolean;
		/** The dialog closes when this succeeds. */
		submit: () => Promise<unknown>;
		onclose: () => void;
		/** What a refusal means here, by HTTP status. */
		errors?: Partial<Record<number, string>>;
		children: Snippet;
		/** Buttons for other things than carrying the dialog out. */
		extra?: Snippet;
	}
	let {
		title,
		action,
		danger = false,
		disabled = false,
		submit,
		onclose,
		errors,
		children,
		extra
	}: Props = $props();

	const id = $props.id();
	/** Gone once a page change has taken the dialog along. */
	let dialog: HTMLDialogElement | null;
	let busy = $state(false);
	let problem = $state('');

	$effect(() => dialog?.showModal());

	async function onsubmit(event: SubmitEvent) {
		event.preventDefault();
		if (busy) return;
		busy = true;
		problem = '';
		try {
			await submit();
			dialog?.close();
		} catch (error) {
			problem = i18n.error(error, errors);
		} finally {
			busy = false;
		}
	}
</script>

<dialog
	bind:this={dialog}
	{onclose}
	aria-labelledby={id}
	class="m-auto w-full max-w-lg rounded-lg p-0 text-ink backdrop:bg-ink/50"
>
	<form {onsubmit} class="flex flex-col gap-4 p-6">
		<h2 {id} class="text-xl">{title}</h2>
		{@render children()}
		{#if problem}<p role="alert" class="rounded-md bg-alarm-pale px-3 py-2 text-alarm">
				{problem}
			</p>{/if}
		<div class="mt-2 flex flex-wrap items-center justify-end gap-2">
			{#if extra}<div class="mr-auto">{@render extra()}</div>{/if}
			<button type="button" class="btn" onclick={() => dialog?.close()}>{i18n.t.cancel}</button>
			<button class="btn {danger ? 'btn-danger' : 'btn-primary'}" disabled={disabled || busy}>
				{action}
			</button>
		</div>
	</form>
</dialog>
