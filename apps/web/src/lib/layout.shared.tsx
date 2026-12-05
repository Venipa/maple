import { RELEASES_PAGE } from '@/lib/releases';
import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';

export const links = [
	{ text: 'Docs', url: '/docs' },
	{ text: 'Themes', url: '/themes' },
	{ text: 'Changelog', url: '/changelog' },
	{ text: 'FAQ', url: '/faq' },
	{ text: 'GitHub', url: 'https://github.com/Venipa/maple', external: true }
];

/** Download at the end of the island. The landing passes the file it picked for the visitor; other pages link the latest release. */
function NavDownload({ href }: { href: string }) {
	return (
		<a className="nav-dl inline-flex h-9 items-center rounded-lg bg-fd-primary px-3.5 text-sm font-semibold text-fd-primary-foreground" href={href}>
			Download
		</a>
	);
}

export function baseOptions(download = `${RELEASES_PAGE}/latest`): BaseLayoutProps {
	return {
		nav: {
			title: (
				<span className="flex items-center gap-2 font-semibold">
					<img src="/maple-mark.svg" alt="" width={22} height={22} />
					Maple
				</span>
			)
		},
		links: [...links, { type: 'custom', secondary: true, on: 'nav', children: <NavDownload href={download} /> }]
	};
}
