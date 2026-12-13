import { baseOptions } from '@/lib/layout.shared';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useSearchContext } from 'fumadocs-ui/contexts/search';
import type { ReactNode } from 'react';

/** The header and footer of every page outside the docs. */
export function SiteLayout({ children }: { children: ReactNode }) {
	return (
		<HomeLayout {...baseOptions()}>
			{children}
			<footer className="small mt-auto bg-fd-card py-10 text-fd-muted-foreground">
				<div className="mx-auto flex w-full max-w-(--page-width) flex-wrap items-center justify-between gap-3 px-(--gutter)">
					<span>Maple, a native client for YouTube Music and your local files.</span>
					<span>
						A YouTube Music–focused fork of <a href="https://github.com/sonorahq/sonora" className="underline hover:text-fd-foreground">Sonora</a> · GPL-3.0-or-later
					</span>
				</div>
			</footer>
		</HomeLayout>
	);
}

export function NotFound() {
	return (
		<SiteLayout>
			<Missing />
		</SiteLayout>
	);
}

/** The 404: the app's empty-cover tile, a search that opens the docs search, and the ways back. */
function Missing() {
	const { setOpenSearch } = useSearchContext();
	return (
		<main className="page grid content-start items-center gap-x-10 gap-y-8 sm:grid-cols-[auto_minmax(0,1fr)]">
			<div aria-hidden="true" className="grid size-32 place-items-center rounded-2xl bg-fd-secondary text-fd-muted-foreground sm:size-44">
				<svg viewBox="0 0 24 24" width="40%" height="40%" fill="none" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" strokeLinejoin="round">
					<path d="M9 18V5l12-2v13" />
					<circle cx="6" cy="18" r="3" />
					<circle cx="18" cy="16" r="3" />
				</svg>
			</div>
			<div className="flex max-w-xl flex-col gap-6">
				<h1 className="page-title">This page isn't in your library.</h1>
				<button
					type="button"
					autoFocus
					onClick={() => setOpenSearch(true)}
					className="missing-search flex h-12 items-center gap-3 rounded-xl bg-fd-secondary px-4 text-left text-fd-muted-foreground"
				>
					<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
						<circle cx="11" cy="11" r="7" />
						<path d="M20 20l-3.5-3.5" />
					</svg>
					Search the docs
				</button>
				<p className="flex gap-6">
					<a className="underline underline-offset-4" href="/docs">Docs</a>
					<a className="underline underline-offset-4" href="/themes">Themes</a>
					<a className="underline underline-offset-4" href="/">Home</a>
				</p>
			</div>
		</main>
	);
}

/** A page that a later phase fills in. */
export function Stub({ title }: { title: string }) {
	return (
		<SiteLayout>
			<main className="page">
				<h1 className="page-title">{title}</h1>
				<p className="page-lede">Coming soon.</p>
			</main>
		</SiteLayout>
	);
}
