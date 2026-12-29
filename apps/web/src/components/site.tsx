import { repo } from '@/lib/data/links';
import { baseOptions } from '@/lib/layout.shared';
import { RELEASES_PAGE } from '@/lib/releases';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useSearchContext } from 'fumadocs-ui/contexts/search';
import type { ReactNode } from 'react';

const footerLinks = [
	['Docs', '/docs'],
	['FAQ', '/faq'],
	['Changelog', '/changelog'],
	['Themes', '/themes'],
	['GitHub', repo],
	['Issues', `${repo}/issues`],
	['Releases', RELEASES_PAGE],
	['GPL-3.0-or-later', `${repo}/blob/master/LICENSE`]
];

/** The footer of every page outside the docs. */
export function SiteFooter() {
	return (
		<footer className="small mt-auto border-t border-fd-border py-10 text-fd-muted-foreground">
			<div className="mx-auto flex w-full max-w-(--page-width) flex-col gap-4 px-(--gutter) [&>p]:max-w-[65ch]">
				<nav aria-label="Footer" className="flex flex-wrap gap-x-6 gap-y-2 text-fd-foreground">
					{footerLinks.map(([text, href]) => (
						<a key={href} href={href} className="underline underline-offset-4">
							{text}
						</a>
					))}
				</nav>
				<p>Maple is an unofficial client and is not affiliated with, endorsed by or sponsored by Google or YouTube.</p>
				<p>
					A native client for YouTube Music and your local files, and a YouTube Music–focused fork of{' '}
					<a href="https://github.com/sonorahq/sonora" className="underline underline-offset-4 hover:text-fd-foreground">
						Sonora
					</a>
					.
				</p>
			</div>
		</footer>
	);
}

/** The header and footer of every page outside the docs. */
export function SiteLayout({ children }: { children: ReactNode }) {
	return (
		<HomeLayout {...baseOptions()}>
			{children}
			<SiteFooter />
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
					className="btn-quiet h-12 justify-start gap-3 px-4"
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
