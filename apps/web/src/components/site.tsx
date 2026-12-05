import { baseOptions } from '@/lib/layout.shared';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { DefaultNotFound } from 'fumadocs-ui/layouts/home/not-found';
import type { ReactNode } from 'react';

/** The header and footer of every page outside the docs. */
export function SiteLayout({ children }: { children: ReactNode }) {
	return (
		<HomeLayout {...baseOptions()}>
			{children}
			<footer className="mt-auto border-t border-fd-border px-6 py-8 text-sm text-fd-muted-foreground">
				<div className="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-3">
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
			<main className="mx-auto w-full max-w-5xl px-6 py-16">
				<h1 className="text-3xl font-semibold">{title}</h1>
				<p className="mt-3 text-fd-muted-foreground">Coming soon.</p>
			</main>
		</SiteLayout>
	);
}
