<script lang="ts">
	import FlowEditor from '#lib/components/flows/FlowEditor.svelte';

	let { data } = $props();
</script>

{#key data.flow.id}
	<FlowEditor flow={data.flow} draft={data.flow} known={data} me={data.me} />
{/key}
