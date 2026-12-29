import { RELEASES_PAGE } from '@/lib/releases';
import { Link } from '@tanstack/react-router';
import { useSearchContext } from 'fumadocs-ui/contexts/search';
import { SidebarCollapseTrigger, SidebarTrigger } from 'fumadocs-ui/components/sidebar/base';
import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';

export const links = [
	{ text: 'Docs', url: '/docs' },
	{ text: 'Themes', url: '/themes' },
	{ text: 'Changelog', url: '/changelog' },
	{ text: 'FAQ', url: '/faq' },
	{ text: 'GitHub', url: 'https://github.com/Venipa/maple', external: true }
];

const brand = (
	<span className="flex items-center gap-2 text-xl font-bold">
		<img src="/maple-mark.svg" alt="" width={26} height={26} />
		Maple
	</span>
);

function Icon({ d }: { d: string }) {
	return (
		<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
			<path d={d} />
		</svg>
	);
}
const MENU = 'M4 7h16M4 12h16M4 17h16';

/** The header of every page. The docs bring their own sidebar, so there its trigger is the phone menu. */
function SiteHeader({ download, docs }: { download: string; docs: boolean }) {
	const { setOpenSearch } = useSearchContext();

	const nav = links.map((link) =>
		link.external ? (
			<a key={link.url} className="site-link" href={link.url}>
				{link.text}
			</a>
		) : (
			// the router marks the link of the current section with aria-current
			<Link key={link.url} to={link.url} className="site-link" onClick={() => document.getElementById('site-menu')?.togglePopover(false)}>
				{link.text}
			</Link>
		)
	);

	return (
		<header id={docs ? 'nd-subnav' : 'nd-nav'} className="site-header sticky top-(--fd-docs-row-1,0px) z-30 [grid-area:header] layout:[--fd-header-height:var(--header-height)]">
			<div className="site-bar">
				<Link to="/" activeOptions={{ exact: true }} className="me-auto">
					{brand}
				</Link>
				<nav aria-label="Main" className="flex gap-1 max-md:hidden">
					{nav}
				</nav>
				<button type="button" className="site-icon" aria-label="Search" title="Search (Ctrl K)" onClick={() => setOpenSearch(true)}>
					<Icon d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4" />
				</button>
				{docs && (
					<SidebarCollapseTrigger className="site-icon max-md:hidden" aria-label="Toggle sidebar">
						<Icon d="M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 4v16" />
					</SidebarCollapseTrigger>
				)}
				<a className="btn" href={download}>
					Download
				</a>
				{docs ? (
					<SidebarTrigger className="site-icon md:hidden" aria-label="Menu">
						<Icon d={MENU} />
					</SidebarTrigger>
				) : (
					<>
						<button type="button" className="site-icon md:hidden" aria-label="Menu" popoverTarget="site-menu">
							<Icon d={MENU} />
						</button>
						<nav id="site-menu" popover="auto" className="site-menu" aria-label="Main">
							{nav}
						</nav>
					</>
				)}
			</div>
		</header>
	);
}

/** Download sits at the end of the header. The landing passes the file it picked for the visitor; other pages link the latest release. */
export function baseOptions(download = `${RELEASES_PAGE}/latest`, docs = false): BaseLayoutProps {
	return {
		// the site is dark only
		themeSwitch: { enabled: false },
		nav: { title: brand, component: <SiteHeader download={download} docs={docs} /> },
		links
	};
}
