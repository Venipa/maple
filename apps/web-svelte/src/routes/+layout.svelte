<script lang="ts">
	import { onMount } from 'svelte';
	import '../app.css';
	import SiteFooter from '$lib/components/SiteFooter.svelte';
	import SiteHeader from '$lib/components/SiteHeader.svelte';
	import { anchors } from '$lib/anchors';
	import { page } from '$app/state';
	import { site } from '$lib/data/links';

	import type { LayoutProps } from './$types';

	let { children, data }: LayoutProps = $props();

	onMount(() => {
		if (!location.hash) requestAnimationFrame(() => scrollTo(0, 0));
		return anchors();
	});
</script>

<svelte:head>
	<link rel="canonical" href="{site}{page.url.pathname}" />
	<meta property="og:site_name" content="Maple" />
	<meta property="og:type" content="website" />
	<meta property="og:url" content="{site}{page.url.pathname}" />
	<meta property="og:image" content="{site}/icon-512.png" />
	<meta name="twitter:card" content="summary" />
</svelte:head>

<SiteHeader stars={data.stars} />

<div class="page-column">
	{@render children()}
	<SiteFooter />
</div>
