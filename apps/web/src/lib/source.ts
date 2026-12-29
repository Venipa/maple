import { loader } from 'fumadocs-core/source';
import { applyMdxPreset } from 'fumadocs-mdx/config';
import { defineDocs } from 'fumadocs-mdx/macro';

/** Code in Maple's greys: ink for the words that carry the line, a green for strings, an amber for values.
 *  The stock dark themes all lean on violet or coral. */
const maple = {
	name: 'maple',
	type: 'dark' as const,
	colors: { 'editor.background': '#141414', 'editor.foreground': '#c9c9c9' },
	tokenColors: [
		{ scope: ['comment', 'punctuation.definition.comment'], settings: { foreground: '#8f8f8f' } },
		{ scope: ['string', 'punctuation.definition.string'], settings: { foreground: '#a9cba4' } },
		{ scope: ['constant', 'variable.other.constant'], settings: { foreground: '#d9bd85' } },
		{ scope: ['keyword', 'storage', 'entity.name', 'support.function', 'support.type.property-name'], settings: { foreground: '#f7f7f7' } }
	]
};

export const docs = defineDocs({
	dir: 'content/docs',
	docs: {
		async: true,
		mdxOptions: applyMdxPreset({ rehypeCodeOptions: { themes: { light: 'github-light', dark: maple } } })
	}
});

export const source = loader({ source: docs.toFumadocsSource(), baseUrl: '/docs' });
