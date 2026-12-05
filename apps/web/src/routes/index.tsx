import { Landing } from '@/components/landing/Landing';
import { planFor } from '@/lib/releases-hook';
import { detect } from '@/lib/releases';
import { createFileRoute } from '@tanstack/react-router';
import { createServerFn } from '@tanstack/react-start';
import { getRequestHeader } from '@tanstack/react-start/server';

/** The visitor's system from their request, so the server renders the download button in its final shape. */
const serverVisitor = createServerFn({ method: 'GET' }).handler(() => {
	const platform = (getRequestHeader('sec-ch-ua-platform') ?? '').replaceAll('"', '');
	return detect(getRequestHeader('user-agent') ?? '', platform ? { platform } : {});
});

export const Route = createFileRoute('/')({
	loader: () => serverVisitor(),
	component: Home,
	head: () => ({ meta: [{ title: 'Maple: YouTube Music and your files, together' }] })
});

function Home() {
	return <Landing initial={planFor(Route.useLoaderData())} />;
}
