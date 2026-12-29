import { seo } from '@/lib/seo';
import { SiteLayout } from '@/components/site';
import { ThemeTile } from '@/components/themes/theme-card';
import { ThemePreview } from '@/components/themes/theme-preview';
import { themes, type CommunityTheme } from '@/lib/data/themes';
import { createFileRoute } from '@tanstack/react-router';
import { useEffect, useMemo, useRef, useState } from 'react';

export const Route = createFileRoute('/themes/')({
	head: () =>
		seo({
			title: 'Community themes · Maple',
			description: 'Themes for Maple that people made and shared. Install one with a click.',
			path: '/themes'
		}),
	component: Gallery
});

const compact = new Intl.NumberFormat('en', { notation: 'compact' });
/** How many tiles a page of the gallery holds, six rows of two. */
const PAGE_SIZE = 12;

function Gallery() {
	const [downloads, setDownloads] = useState<Record<string, number> | null>(null);
	/** The order the counts had when they first arrived; later counts never reshuffle the cards. */
	const [order, setOrder] = useState<CommunityTheme[]>(themes);
	const [query, setQuery] = useState('');
	const [current, setCurrent] = useState(0);
	const [previewed, setPreviewed] = useState<{ family: CommunityTheme; variant: string } | null>(null);
	const top = useRef<HTMLLabelElement>(null);

	useEffect(() => {
		// The counts live in the Worker, which the static site does not have.
		if (import.meta.env.VITE_STATIC === '1') return;
		fetch('/api/themes/downloads')
			.then((res) => (res.ok ? res.json() : null))
			.then((counts: Record<string, number> | null) => {
				if (!counts) return;
				setDownloads(counts);
				setOrder([...themes].sort((a, b) => (counts[b.id] ?? 0) - (counts[a.id] ?? 0)));
			})
			.catch(() => {});
	}, []);

	const found = useMemo(() => {
		const words = query.toLowerCase().split(/\s+/).filter(Boolean);
		if (!words.length) return order;
		return order.filter((theme) => {
			const text = [theme.name, ...theme.authors, ...theme.variants.map((v) => v.name)].join(' ').toLowerCase();
			return words.every((w) => text.includes(w));
		});
	}, [order, query]);
	const pages = Math.max(1, Math.ceil(found.length / PAGE_SIZE));
	const shown = found.slice(current * PAGE_SIZE, (current + 1) * PAGE_SIZE);

	function go(index: number) {
		setCurrent(Math.min(Math.max(index, 0), pages - 1));
		top.current?.scrollIntoView({ block: 'start', behavior: 'smooth' });
	}

	async function record(id: string) {
		if (import.meta.env.VITE_STATIC === '1') return;
		try {
			const res = await fetch(`/api/themes/${id}/download`, { method: 'POST', keepalive: true });
			if (res.ok) {
				const { count } = await res.json();
				setDownloads((d) => ({ ...d, [id]: count }));
			}
		} catch {}
	}

	return (
		<SiteLayout>
			<main className="page">
				<h1 className="page-title rise">Community themes</h1>
				<p className="page-lede rise rise-late">
					Colour themes for Maple, made by people who use it. Install one in a click, or <a className="text-fd-foreground underline underline-offset-4" href="/docs/themes#format">write your own</a> and{' '}
					<a className="text-fd-foreground underline underline-offset-4" href="/themes/submit">submit it</a>.
				</p>

				<label ref={top} className="mt-(--gap-block) mb-(--gap-block) flex h-11 max-w-sm scroll-mt-24 items-center gap-2 rounded-lg border border-fd-border px-3 text-fd-muted-foreground focus-within:border-fd-muted-foreground">
					<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
						<circle cx="11" cy="11" r="7" />
						<path d="M20 20l-3.5-3.5" />
					</svg>
					<input
						type="search"
						placeholder="Search themes or authors"
						aria-label="Search themes"
						value={query}
						onChange={(e) => {
							setQuery(e.target.value);
							setCurrent(0);
						}}
						className="min-w-0 flex-1 bg-transparent text-fd-foreground outline-none placeholder:text-fd-muted-foreground"
					/>
				</label>

				{!found.length && <p className="text-fd-muted-foreground">No theme matches "{query.trim()}".</p>}

				<ul className="m-0 grid list-none grid-cols-1 gap-x-8 gap-y-12 p-0 min-[720px]:grid-cols-2">
					{shown.map((theme) => {
						const count = downloads?.[theme.id] ?? 0;
						return (
							<ThemeTile
								key={theme.id}
								name={theme.name}
								authors={theme.authors}
								github={theme.github}
								variants={theme.variants}
								onPreview={(variant) => setPreviewed({ family: theme, variant })}
								// The count's room is kept before the numbers arrive, so the row never shifts.
								meta={
									<span
										className={`small flex min-w-[4.5ch] flex-none items-center justify-end gap-0.5 tabular-nums text-fd-muted-foreground ${downloads ? '' : 'invisible'}`}
										title={downloads ? `${count} ${count === 1 ? 'download' : 'downloads'}` : undefined}
									>
										<svg viewBox="0 0 24 24" width="12" height="12" fill="none" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
											<path d="M12 5v14M6 13l6 6 6-6" />
										</svg>
										{downloads ? compact.format(count) : '0'}
									</span>
								}
								actions={
									<>
										<a className="btn" href={theme.link} onClick={() => record(theme.id)}>
											Install
										</a>
										<a className="btn-quiet" href={theme.download.href} download={theme.download.name} onClick={() => record(theme.id)}>
											Download
										</a>
									</>
								}
							/>
						);
					})}
				</ul>

				{pages > 1 && (
					<nav aria-label="Pages" className="mt-10 flex flex-wrap justify-center gap-2">
						<button type="button" className="btn-quiet" aria-label="Previous page" disabled={current === 0} onClick={() => go(current - 1)}>
							‹
						</button>
						{Array.from({ length: pages }, (_, i) => (
							<button key={i} type="button" className={`${i === current ? 'btn' : 'btn-quiet'} min-w-10 tabular-nums`} aria-current={i === current ? 'page' : undefined} onClick={() => go(i)}>
								{i + 1}
							</button>
						))}
						<button type="button" className="btn-quiet" aria-label="Next page" disabled={current === pages - 1} onClick={() => go(current + 1)}>
							›
						</button>
					</nav>
				)}

				{previewed && (
					<ThemePreview theme={previewed} onChange={(variant) => setPreviewed({ ...previewed, variant })} onClose={() => setPreviewed(null)} onRecord={record} />
				)}
			</main>
		</SiteLayout>
	);
}
