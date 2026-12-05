<script lang="ts">
	import About from '$lib/components/About.svelte';
	import Community from '$lib/components/Community.svelte';
	import Hero from '$lib/components/Hero.svelte';
	import Install from '$lib/components/Install.svelte';
	import Preview from '$lib/components/Preview.svelte';

	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>Maple: a native YouTube Music client</title>
	<meta
		name="description"
		content="Maple is a native desktop client for YouTube Music and your local files. Written in Rust with GPUI. Free software for Windows, macOS and Linux."
	/>
	<meta property="og:title" content="Maple: a native YouTube Music client" />
	<meta
		property="og:description"
		content="Maple is a native desktop client for YouTube Music and your local files. Free software for Windows, macOS and Linux."
	/>
</svelte:head>

<Hero version={data.version} />
<Preview />
<Install />
<About />
<Community languages={data.languages} strings={data.strings} done={data.done} />
