import { neighbours, PageFooter } from '@/components/docs/page-footer';
import { useMDXComponents } from '@/components/mdx';
import { baseOptions } from '@/lib/layout.shared';
import { docs, source } from '@/lib/source';
import { createFileRoute, notFound, useLocation } from '@tanstack/react-router';
import { createServerFn } from '@tanstack/react-start';
import { useFumadocsLoader } from 'fumadocs-core/source/client';
import { DocsLayout } from 'fumadocs-ui/layouts/notebook';
import { DocsBody, DocsDescription, DocsPage, DocsTitle } from 'fumadocs-ui/layouts/notebook/page';
import { Suspense, use } from 'react';

export const Route = createFileRoute('/docs/$')({
	component: Page,
	loader: async ({ params }) => {
		const slugs = params._splat?.split('/') ?? [];
		const data = await serverLoader({ data: slugs });
		await docs.getPage(data.path)?.preload();
		return data;
	}
});

const serverLoader = createServerFn({ method: 'GET' })
	.validator((slugs: string[]) => slugs)
	.handler(async ({ data: slugs }) => {
		const page = source.getPage(slugs);
		if (!page) throw notFound();
		return {
			path: page.path,
			pageTree: await source.serializePageTree(source.getPageTree())
		};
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
	return (
		<DocsLayout {...baseOptions()} nav={{ ...baseOptions().nav, mode: 'top' }} tree={data.pageTree}>
			<Suspense>
				<Content path={data.path} footer={neighbours(data.pageTree, pathname)} />
			</Suspense>
		</DocsLayout>
	);
}
