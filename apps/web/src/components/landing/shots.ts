import type { ThemeId } from '@/components/app-mock/palettes';

/** Real captures of Maple, in `public/shots/<theme id>.webp` at 1556 x 967. Null draws the window from the theme's values. */
export const SHOTS: Record<ThemeId, string | null> = {
	'maple-dark': null,
	nord: null,
	gruvbox: null,
	'rose-pine': null,
	solarized: null,
	catppuccin: null
};

export const SHOT_SIZE = { width: 1556, height: 967 } as const;
