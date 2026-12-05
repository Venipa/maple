<script lang="ts">
	import { menu, type Item } from '$lib/mock/menu.svelte';
	import { accounts } from '$lib/mock/accounts.svelte';
	import { together } from '$lib/mock/together.svelte';
	import Icon from './Icon.svelte';

	let { onmembers }: { onmembers: () => void } = $props();

	const glyph = 'monitor-speaker';

	function sheet() {
		const items: Item[] = [];
		if (together.kind) {
			items.push({
				id: 'members',
				label: 'Members',
				icon: 'user',
				faces: together.people.slice(0, 3),
				onclick: onmembers
			});
		}
		if (together.kind === 'session') {
			items.push(
				{
					id: 'session-code',
					label: 'Show Session code',
					icon: 'rectangle-ellipsis',
					onclick: () => together.show(true)
				},
				{
					id: 'session-leave',
					label: together.hosting ? 'End Session' : 'Leave Session',
					icon: 'log-out',
					onclick: () => together.leave()
				}
			);
		} else if (!together.kind) {
			items.push(
				{
					id: 'session-start',
					label: 'Start a Session',
					icon: 'users-round-collaboration',
					onclick: () => {
						together.start();
						together.show(true);
					}
				},
				{
					id: 'session-join',
					label: 'Join a Session…',
					icon: 'rectangle-ellipsis',
					onclick: () => together.ask(true)
				}
			);
		}
		return { items, width: 260 };
	}
</script>

<button
	type="button"
	class="sessions"
	class:busy={together.busy}
	class:open={menu.owner === 'sessions'}
	title="Sessions"
	aria-label="Sessions"
	aria-haspopup="menu"
	onclick={(event) =>
		menu.from(event.currentTarget, 'sessions', sheet, { align: 'end', above: true })}
>
	<span class="glyph">
		<Icon name={glyph} />
		{#if together.busy}<span class="dot"></span>{/if}
	</span>
</button>

<style>
	.sessions {
		display: inline-flex;
		flex: none;
		align-items: center;
		justify-content: center;
		width: 32px;
		height: 26px;
		border: 0;
		border-radius: var(--m-radius);
		background: none;
		color: var(--m-muted-foreground);
		cursor: pointer;
	}

	.sessions.busy {
		color: var(--m-foreground);
	}

	.sessions:hover,
	.sessions.open {
		background: var(--m-secondary-hover);
	}

	.glyph {
		position: relative;
		display: flex;
	}

	.dot {
		position: absolute;
		top: -2px;
		left: -2px;
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--m-primary);
		box-shadow: 0 0 0 1.5px var(--m-secondary);
	}
</style>
