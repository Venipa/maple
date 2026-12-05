import { NavMotion } from '@/components/nav-motion';
import { WindowScrollbar } from '@/components/window-scrollbar';
import appCss from '@/styles/app.css?url';
import { createRootRoute, HeadContent, Outlet, Scripts } from '@tanstack/react-router';
import { RootProvider } from 'fumadocs-ui/provider/tanstack';

export const Route = createRootRoute({
	head: () => ({
		meta: [
			{ charSet: 'utf-8' },
			{ name: 'viewport', content: 'width=device-width, initial-scale=1' },
			{ title: 'Maple' },
			{ name: 'description', content: 'A native desktop client for YouTube Music and your local files.' },
			{ name: 'theme-color', content: '#ff8a65' }
		],
		links: [
			{ rel: 'stylesheet', href: appCss },
			{ rel: 'icon', href: '/favicon.ico', sizes: '48x48' },
			{ rel: 'icon', href: '/favicon.svg', type: 'image/svg+xml' },
			{ rel: 'apple-touch-icon', href: '/apple-touch-icon.png' },
			{ rel: 'manifest', href: '/site.webmanifest' }
		]
	}),
	component: () => (
		<html lang="en" suppressHydrationWarning>
			<head>
				<HeadContent />
			</head>
			<body className="flex min-h-screen flex-col">
				<RootProvider>
					<Outlet />
					<NavMotion />
					<WindowScrollbar />
				</RootProvider>
				<Scripts />
			</body>
		</html>
	)
});
