import { AppButton, MenuPath } from '@/components/docs/menu-path';
import { Roadmap } from '@/components/docs/roadmap';
import { Callout } from 'fumadocs-ui/components/callout';
import defaultMdxComponents from 'fumadocs-ui/mdx';
import type { MDXComponents } from 'mdx/types';

export function getMDXComponents(components?: MDXComponents) {
	return { ...defaultMdxComponents, Callout, MenuPath, AppButton, Roadmap, ...components } satisfies MDXComponents;
}

export const useMDXComponents = getMDXComponents;

declare global {
	type MDXProvidedComponents = ReturnType<typeof getMDXComponents>;
}
