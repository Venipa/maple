import { baseOptions } from '@/lib/layout.shared';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { DefaultNotFound } from 'fumadocs-ui/layouts/home/not-found';
import type { ReactNode } from 'react';

/** The header and footer of every page outside the docs. */
export function SiteLayout({ children }: { children: ReactNode }) {
	return (
		<HomeLayout {...baseOptions()}>
			{children}
			<footer className="small mt-auto bg-fd-card py-10 text-fd-muted-foreground">
				<div className="mx-auto flex w-full max-w-(--page-width) flex-wrap items-center justify-between gap-3 px-(--gutter)">
					<span>Maple, a native client for YouTube Music and your local files.</span>
					<span>GPL-3.0-or-later</span>
				</div>
			</footer>
		</HomeLayout>
	);
}

export function NotFound() {
	return (
		<SiteLayout>
			<DefaultNotFound />
		</SiteLayout>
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
