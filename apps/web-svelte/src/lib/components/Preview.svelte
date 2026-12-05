<script lang="ts">
	import { onMount } from 'svelte';
	import Gallery from './Gallery.svelte';
	import AppMock from './mock/AppMock.svelte';

	const FULL = 1170;
	const FRAME = 2;

	// TODO(owner): add real Maple screenshots to static/ and list them here as { src, alt, width, height }.
	// The screenshots inherited from the original website were removed, so narrow screens show the placeholder below until then.
	const shots: { src: string; alt: string; width: number; height: number }[] = [];

	let column = $state<HTMLElement | null>(null);
	let mounted = $state(false);
	let small = $state(true);

	onMount(() => {
		if (!column) return;

		small = column.clientWidth < FULL + FRAME;
		mounted = true;

		const watch = new ResizeObserver(([entry]) => {
			small = entry.target.clientWidth < FULL + FRAME;
		});
		watch.observe(column);
		return () => watch.disconnect();
	});
</script>

{#snippet placeholder()}
	<div class="placeholder" data-placeholder="screenshot">
		<img src="/maple-mark.svg" width="64" height="64" alt="" />
		<p>Screenshots of Maple are coming. The live preview shows on wider screens.</p>
	</div>
{/snippet}

<section id="preview" class="preview section">
	<span class="cross start"></span>
	<span class="cross end"></span>

	<div class="page">
		<figure class="shot" data-enter style="--enter: 0.35s" bind:this={column}>
			{#if !mounted}
				<div class="narrow">
					{#if shots.length}<Gallery items={shots} />{:else}{@render placeholder()}{/if}
				</div>
				<div class="frame live ghost" aria-hidden="true"></div>
			{:else if small}
				{#if shots.length}<Gallery items={shots} />{:else}{@render placeholder()}{/if}
			{:else}
				<div class="frame live">
					<AppMock />
				</div>
			{/if}
		</figure>
	</div>
</section>

<style>
	.placeholder {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 12px;
		width: 100%;
		padding: 40px 20px;
		border: 1px dashed var(--border);
		border-radius: 14px;
		color: var(--muted-fg);
		font-size: 13px;
		text-align: center;
	}

	.preview {
		padding: 0 0 72px;
	}

	.preview .page {
		display: flex;
		flex-direction: column;
		align-items: center;
	}

	.shot {
		display: flex;
		flex-direction: column;
		align-items: center;
		width: 100%;
		margin: 0;
	}

	.frame {
		width: max-content;
		max-width: 100%;
		border: 1px solid var(--border);
		border-radius: 14px;
		overflow: hidden;
		background: var(--bg);
		box-shadow: var(--shadow);
	}

	.frame.live {
		box-shadow: var(--shadow), var(--glow);
	}

	/* before hydration the server markup holds both views and the viewport picks one, so nothing swaps on screen */
	.narrow {
		width: 100%;
	}

	.ghost {
		display: none;
		width: 1172px;
		height: 732px;
	}

	@media (min-width: 1280px) {
		.narrow {
			display: none;
		}

		.ghost {
			display: block;
		}
	}

	@media (max-width: 900px) {
		.preview {
			padding: 0 0 48px;
		}
	}
</style>
