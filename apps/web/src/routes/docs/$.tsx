import { seo } from '@/lib/seo';
import { neighbours, PageFooter } from '@/components/docs/page-footer';
import { useMDXComponents } from '@/components/mdx';
import { baseOptions } from '@/lib/layout.shared';
import { docs, source } from '@/lib/source';
import { createFileRoute, notFound, useLocation } from '@tanstack/react-router';
import { useFumadocsLoader } from 'fumadocs-core/source/client';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/notebook/page';
import { Suspense, use } from 'react';

export const Route = createFileRoute('/docs/$')({
	component: Page,
	// Runs in the browser too, so the static site needs no server: the tree holds only plain
	// strings, and each page's body loads on its own.
	loader: async ({ params }) => {
		const page = source.getPage(params._splat?.split('/').filter(Boolean) ?? []);
		if (!page) throw notFound();
		await docs.getPage(page.path)?.preload();
		return {
			path: page.path,
			url: page.url,
			title: page.data.title,
			description: page.data.description ?? '',
			pageTree: source.getPageTree()
		};
	},
	head: ({ loaderData }) =>
		loaderData
			? seo({ title: `${loaderData.title} · Maple docs`, description: loaderData.description, path: loaderData.url })
			: {}
});

function Content({ path, footer }: { path: string; footer: ReturnType<typeof neighbours> }) {
	const page = docs.getPage(path);
	if (!page) throw new Error(`unknown page: ${path}`);
	const { toc } = use(page.load());
	const MDX = page.body;
	return (
		<DocsPage toc={toc} footer={{ items: footer }} slots={{ footer: PageFooter }}>
			<DocsTitle>{page.title}</DocsTitle>
			<DocsDescription>{page.description}</DocsDescription>
			<DocsBody>
				<MDX components={useMDXComponents()} />
			</DocsBody>
		</DocsPage>
	);
}

function Page() {
	const data = useFumadocsLoader(Route.useLoaderData());
	const { pathname } = useLocation();
	const options = baseOptions(undefined, true);
	return (
		<DocsLayout {...options} nav={{ ...options.nav, mode: 'top' }} tree={data.pageTree}>
			<Suspense>
				<Content path={data.path} footer={neighbours(data.pageTree, pathname)} />
			</Suspense>
		</DocsLayout>
	);
}
