import type { FooterProps } from 'fumadocs-ui/layouts/notebook/page';
import type { Root } from 'fumadocs-core/page-tree';
import { findNeighbour } from 'fumadocs-core/page-tree';

/** The previous and next docs pages around `url`, in sidebar order. */
export function neighbours(tree: Root, url: string): FooterProps['items'] {
	const { previous, next } = findNeighbour(tree, url);
	return { previous, next };
}

/** Previous and next on a tone step, each page named at heading size with its one-line description. */
export function PageFooter({ items }: FooterProps) {
	const { previous, next } = items ?? {};
	if (!previous && !next) return null;
	return (
		<nav aria-label="More docs" className="mt-16 grid gap-2 sm:grid-cols-2">
			{previous ? <Step item={previous} label="Previous" /> : <span className="max-sm:hidden" />}
			{next && <Step item={next} label="Next" end />}
		</nav>
	);
}

function Step({ item, label, end }: { item: NonNullable<NonNullable<FooterProps['items']>['next']>; label: string; end?: boolean }) {
	return (
		<a
			href={item.url}
			className={`docs-step flex flex-col gap-1 rounded-2xl bg-fd-card p-5 ${end ? 'sm:items-end sm:text-right' : ''}`}
		>
			<span className="small text-fd-muted-foreground">{label}</span>
			<span className="heading">{item.name}</span>
			{item.description && <span className="small text-fd-muted-foreground">{item.description}</span>}
		</a>
	);
}
