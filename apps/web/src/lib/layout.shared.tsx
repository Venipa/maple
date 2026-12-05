import type { BaseLayoutProps } from 'fumadocs-ui/layouts/shared';

export const links = [
	{ text: 'Docs', url: '/docs' },
	{ text: 'Themes', url: '/themes' },
	{ text: 'Changelog', url: '/changelog' },
	{ text: 'FAQ', url: '/faq' },
	{ text: 'GitHub', url: 'https://github.com/Venipa/maple', external: true }
];

export function baseOptions(): BaseLayoutProps {
	return {
		nav: {
			title: (
				<span className="flex items-center gap-2 font-semibold">
					<img src="/maple-mark.svg" alt="" width={22} height={22} />
					Maple
				</span>
			)
		},
		links
	};
}
