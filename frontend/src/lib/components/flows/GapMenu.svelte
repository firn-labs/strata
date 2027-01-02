<script lang="ts">
	import type { DocumentType } from '#lib/api.ts';
	import { FIELDS } from '#lib/flow.ts';
	import { i18n } from '#lib/i18n/index.svelte.ts';
	import { fieldName } from '#lib/words.ts';
	import Menu from '../Menu.svelte';

	interface Props {
		types: DocumentType[];
		kept: string[];
		insert: (gap: string) => void;
	}
	let { types, kept, insert }: Props = $props();

	const fields = $derived([
		...new Set([
			...kept.map((name) => `input.${name}`),
			...types.flatMap(({ fields }) => fields.map(({ key }) => `meta.${key}`)),
			...FIELDS,
			'document'
		])
	]);
	/** Types may have different fields of the same name. */
	const items = $derived(
		fields.map((field) => {
			const label = fieldName(field, types);
			const twice = fields.some((other) => other !== field && fieldName(other, types) === label);
			return { label: twice ? `${label} (${field})` : label, run: () => insert(`{{${field}}}`) };
		})
	);
</script>

<Menu {items} label={i18n.t.flows.details.insert} />
