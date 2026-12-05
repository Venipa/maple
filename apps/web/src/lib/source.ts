import { loader } from 'fumadocs-core/source';
import { applyMdxPreset } from 'fumadocs-mdx/config';
import { defineDocs } from 'fumadocs-mdx/macro';

export const docs = defineDocs({
	dir: 'content/docs',
	docs: {
		async: true,
		// The default dark code theme is violet; vesper is black with peach, close to Maple's own colours.
		mdxOptions: applyMdxPreset({ rehypeCodeOptions: { themes: { light: 'github-light', dark: 'vesper' } } })
	}
});

export const source = loader({ source: docs.toFumadocsSource(), baseUrl: '/docs' });
