<script lang="ts">
	let { size = 22 }: { size?: number } = $props();
</script>

<img src="/favicon.svg" width={size} height={size} alt="" aria-hidden="true" />

<style>
	img {
		flex-shrink: 0;
		border-radius: 24%;
	}
</style>
