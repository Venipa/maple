import { WindowScrollbar } from '@/components/window-scrollbar';
import appCss from '@/styles/app.css?url';
import gabarito from '@fontsource-variable/gabarito/files/gabarito-latin-wght-normal.woff2?url';
import { createRootRoute, HeadContent, Outlet, Scripts } from '@tanstack/react-router';
import { RootProvider } from 'fumadocs-ui/provider/tanstack';

const RYBBIT_HOST: string | undefined = import.meta.env.MAPLE_RYBBIT_HOST;
const RYBBIT_SITE: string | undefined = import.meta.env.MAPLE_RYBBIT_SITE_ID;
/** Rybbit page views, only in a production build made with both values (the Pages workflow passes
 *  the repository secrets of the same names), so dev servers and local builds never send any. */
const analytics =
	import.meta.env.PROD && RYBBIT_HOST && RYBBIT_SITE
		? [{ src: `${RYBBIT_HOST}/api/script.js?siteId=${encodeURIComponent(RYBBIT_SITE)}`, defer: true }]
		: [];

export const Route = createRootRoute({
	head: () => ({
		scripts: analytics,
		meta: [
			{ charSet: 'utf-8' },
			{ name: 'viewport', content: 'width=device-width, initial-scale=1' },
			{ title: 'Maple' },
			{ name: 'description', content: 'A native desktop client for YouTube Music and your local files.' },
			{ name: 'theme-color', content: '#0a0a0a' },
			{ name: 'color-scheme', content: 'dark' },
			{ property: 'og:site_name', content: 'Maple' },
			{ property: 'og:type', content: 'website' },
			{ property: 'og:locale', content: 'en_US' },
			{ name: 'twitter:card', content: 'summary_large_image' }
		],
		links: [
			{ rel: 'preload', href: gabarito, as: 'font', type: 'font/woff2', crossOrigin: 'anonymous' },
			{ rel: 'stylesheet', href: appCss },
			{ rel: 'icon', href: '/favicon.ico', sizes: '48x48' },
			{ rel: 'icon', href: '/favicon.svg', type: 'image/svg+xml' },
			{ rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
			{ rel: 'manifest', href: '/site.webmanifest' }
		]
	}),
	component: () => (
		<html lang="en" className="dark" style={{ colorScheme: 'dark', backgroundColor: '#0a0a0a' }} suppressHydrationWarning>
			<head>
				<HeadContent />
			</head>
			<body className="flex min-h-screen flex-col">
				<RootProvider search={{ options: { type: 'static' } }} theme={{ forcedTheme: 'dark', defaultTheme: 'dark', enableSystem: false }}>
					<Outlet />
					<WindowScrollbar />
				</RootProvider>
				<Scripts />
			</body>
		</html>
	)
});
