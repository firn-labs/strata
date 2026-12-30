<script lang="ts">
	import { upload } from '#lib/api.ts';
	import { contentTypeOf } from '#lib/files.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import Dialog from './Dialog.svelte';

	interface Props {
		/** The document. */
		id: string;
		onclose: () => void;
		ondone: () => Promise<void>;
	}
	let { id, onclose, ondone }: Props = $props();
	const t = $derived(i18n.t);

	let files = $state<FileList>();
	let comment = $state('');
	let progress = $state<number>();

	async function submit() {
		const file = files?.[0];
		if (!file) return;
		progress = 0;
		try {
			await upload(id, file, contentTypeOf(file), comment.trim(), (p) => (progress = p));
			await ondone();
		} finally {
			progress = undefined;
		}
	}
</script>

<Dialog
	title={t.document.newVersionTitle}
	action={t.document.fileVersion}
	disabled={!files?.length}
	{submit}
	{onclose}
>
	<label class="label">
		{t.document.file}
		<input
			class="field py-2 file:mr-3 file:rounded file:border-0 file:bg-ice file:px-3 file:py-1 file:font-medium"
			type="file"
			bind:files
			required
		/>
	</label>
	<label class="label">
		<span>{t.document.comment} <span class="hint">({t.optional})</span></span>
		<input class="field" bind:value={comment} maxlength="500" />
	</label>
	{#if progress !== undefined}
		<label class="hint">
			{t.filing.sending}, {Math.round(progress * 100)} %
			<progress class="progress" value={progress}></progress>
		</label>
	{/if}
</Dialog>
