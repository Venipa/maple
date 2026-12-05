<script lang="ts">
	import type { Language } from '$lib/data/languages';
	import { reveal } from '$lib/reveal';
	import { desktop, repo } from '$lib/data/links';
	import Flag from './Flag.svelte';

	let { languages, strings, done }: { languages: Language[]; strings: number; done: number } =
		$props();
</script>

<section id="community" class="section">
	<span class="cross start"></span>
	<span class="cross end"></span>

	<div class="page">
		<div class="section-head" use:reveal>
			<span class="kicker">Community</span>
			<h2>Get involved</h2>
		</div>

		<div class="wire cols" use:reveal>
			<div class="talk">
				<div class="block">
					<span class="kicker">Project</span>
					<div class="plain">
						<a href="{repo}/issues">Issues</a>
						<a href="{desktop}/CONTRIBUTING.md">Contributing</a>
						<a href="/changelog">Changelog</a>
					</div>
				</div>
			</div>

			<div class="langs">
				<div class="head">
					<span class="kicker">Translations</span>
					<p>{strings} strings · {languages.length} languages · {done} complete</p>
				</div>

				<ul>
					{#each languages as language (language.code)}
						<li>
							<Flag code={language.flag} />
							<span class="name">{language.name}</span>
							<span class="mono code">{language.code}</span>
							<span class="bar" aria-hidden="true">
								<span class="fill" style:width="{language.share}%"></span>
							</span>
							<span class="mono share" class:full={language.share === 100}>{language.share}%</span>
						</li>
					{/each}
				</ul>

				<a class="more" href="{desktop}/README.md#translations">
					Add a language
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg>
				</a>
			</div>
		</div>
	</div>
</section>

<style>
	.page {
		padding-bottom: 72px;
	}

	.cols {
		grid-template-columns: minmax(0, 5fr) minmax(0, 7fr);
	}

	.talk {
		display: flex;
		flex-direction: column;
	}

	.block {
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 24px;
		border-bottom: 1px solid var(--line);
	}

	.plain {
		display: flex;
		gap: 18px;
		font-size: 14px;
	}

	.plain a {
		text-decoration: underline;
		text-decoration-color: var(--faint);
		text-underline-offset: 3px;
	}

	.plain a:hover {
		text-decoration-color: var(--fg);
	}

	.langs {
		display: flex;
		flex-direction: column;
	}

	.head {
		display: flex;
		flex-direction: column;
		gap: 10px;
		padding: 24px 24px 18px;
		border-bottom: 1px solid var(--line);
	}

	.head p {
		font-size: 13px;
		color: var(--muted-fg);
	}

	ul {
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		display: grid;
		grid-template-columns: 14px minmax(0, 1fr) 44px minmax(60px, 120px) 40px;
		align-items: center;
		gap: 12px;
		height: 36px;
		padding: 0 24px;
		border-bottom: 1px solid var(--line);
		font-size: 13px;
	}

	li:hover {
		background: var(--secondary);
	}

	.name {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.code {
		font-size: 11px;
		color: var(--faint);
	}

	.bar {
		height: 1px;
		background: var(--line);
	}

	.fill {
		display: block;
		height: 3px;
		margin-top: -1px;
		border-radius: 2px;
		background: var(--dim);
	}

	.share {
		text-align: right;
		font-size: 11px;
		font-variant-numeric: tabular-nums;
		color: var(--dim);
	}

	.share.full {
		color: var(--fg);
	}

	.more {
		display: flex;
		align-items: center;
		gap: 6px;
		margin-top: auto;
		padding: 16px 24px;
		font-size: 13px;
		color: var(--muted-fg);
	}

	.more:hover {
		color: var(--fg);
	}

	.more svg {
		width: 11px;
		height: 11px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}

	@media (max-width: 900px) {
		.page {
			padding-bottom: 48px;
		}

		.cols {
			grid-template-columns: minmax(0, 1fr);
		}

		.block,
		.head {
			padding: 18px 16px;
		}

		li {
			grid-template-columns: 14px minmax(0, 1fr) 40px;
			padding: 0 16px;
		}

		.bar,
		.code {
			display: none;
		}

		.more {
			padding: 14px 16px;
		}
	}
</style>
