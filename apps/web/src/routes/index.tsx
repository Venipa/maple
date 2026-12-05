import { SiteLayout } from '@/components/site';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/')({ component: Home });

// Placeholder hero, phase L replaces it.
function Home() {
	return (
		<SiteLayout>
			<main className="mx-auto w-full max-w-5xl px-6 py-24">
				<h1 className="text-5xl font-bold tracking-tight">Maple</h1>
				<p className="mt-4 text-lg text-fd-muted-foreground">
					A native desktop client for YouTube Music and your local files.
				</p>
			</main>
		</SiteLayout>
	);
}
