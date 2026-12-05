import { HomeWindow, Scaled, WINDOW } from '@/components/app-mock/AppWindow';
import type { Palette } from '@/components/app-mock/palettes';

/**
 * The Maple window painted in a theme's colours: the same drawing the landing uses, the real app's home screen
 * at its real proportions, read from the theme file's tokens. It is not the app, only enough of it to judge a
 * palette. The window scales with the width it is given, so `fit` (the gallery and its dialog) needs no extra
 * sizing and is kept only for the callers that pass it.
 */
export function ThemeWindow({ colors }: { colors: Record<string, string>; fit?: boolean }) {
	const c = colors;
	return (
		<Scaled
			width={WINDOW.width}
			colors={{
				background: c.background,
				foreground: c.foreground,
				border: c.border,
				muted: c.muted,
				muted_foreground: c.muted_foreground,
				secondary: c.secondary,
				primary: c.primary,
				primary_foreground: c.primary_foreground,
				sidebar: c.sidebar,
				sidebar_accent: c.sidebar_accent,
				popover: c.popover,
				progress_bar: c.progress_bar,
				table_hover: c.table_hover,
				sidebar_border: c.sidebar_border,
				title_bar_border: c.title_bar_border,
				table_head: c.table_head,
				table_head_foreground: c.table_head_foreground,
				table_row_border: c.table_row_border,
				table_active: c.table_active,
				table_active_border: c.table_active_border
			} satisfies Palette}
		>
			<HomeWindow />
		</Scaled>
	);
}
