import { ThemeWindow } from '@/components/themes/theme-window';
import { variant } from '@/lib/data/themes';
import { darkColors } from '@/lib/mock/theme';
import { check } from '@/lib/theme-file';
import { createFileRoute } from '@tanstack/react-router';
import { useEffect, useState } from 'react';

export const Route = createFileRoute('/themes/shot')({
	head: () => ({ meta: [{ title: 'Theme screenshot · Maple' }, { name: 'robots', content: 'noindex' }] }),
	component: Shot
});

/**
 * The handle the theme screenshot script drives the page through. It lives on `window` so a
 * headless browser can load a theme file it was handed without the site knowing about it.
 */
type Handle = {
	/** Checks a theme's files the way the gallery does and returns each variant's file name and title, in the order Maple lists them. */
	load(id: string, entries: [string | null, string][]): [string, string][];
	/** Paints the window with a loaded variant, by title. */
	use(title: string): void;
	go(stop: unknown): void;
};

function Shot() {
	const [colors, setColors] = useState<Record<string, string>>(darkColors);
	const [ready, setReady] = useState(false);

	useEffect(() => {
		const palettes = new Map<string, Record<string, string>>();
		const handle: Handle = {
			load(id, entries) {
				const checked = check(id, entries, (reason) => {
					throw new Error(reason);
				});
				return checked.map(([stem, file]) => {
					const painted = variant(stem ?? id, file);
					palettes.set(painted.title, painted.colors);
					return [stem ?? id, painted.title] as [string, string];
				});
			},
			use: (title) => setColors(palettes.get(title) ?? darkColors),
			go() {}
		};
		(window as unknown as { mapleShot: Handle }).mapleShot = handle;
		setReady(true);
	}, []);

	return (
		<div data-ready={ready || undefined} className="flex justify-center py-6">
			<div className="w-[1170px] flex-none">
				<ThemeWindow colors={colors} />
			</div>
		</div>
	);
}
