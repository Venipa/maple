/**
 * The colours the drawn window wears: values copied from Maple's own themes, the built-in dark theme
 * (apps/desktop/crates/ui/src/theme.rs) and the bundled files in apps/desktop/assets/themes.
 */
export type Palette = {
	background: string;
	foreground: string;
	border: string;
	muted: string;
	muted_foreground: string;
	secondary: string;
	primary: string;
	primary_foreground: string;
	sidebar: string;
	sidebar_accent: string;
	popover: string;
	progress_bar: string;
	table_hover: string;
	/** Tokens only a full theme file sets; the drawn window falls back to the ones above without them. */
	sidebar_border?: string;
	title_bar_border?: string;
	table_head?: string;
	table_head_foreground?: string;
	table_row_border?: string;
	table_active?: string;
	table_active_border?: string;
};

export const THEME_IDS = ['maple-dark', 'nord', 'gruvbox', 'rose-pine', 'solarized', 'catppuccin'] as const;
export type ThemeId = (typeof THEME_IDS)[number];

export type Theme = { id: ThemeId; name: string; file: string; colors: Palette };

export const THEMES: Theme[] = [
	{
		id: 'maple-dark',
		name: 'Maple dark',
		file: 'the built-in Dark theme',
		colors: {
			background: '#0a0a0a',
			foreground: '#fafafa',
			border: '#50505066',
			muted: '#262626',
			muted_foreground: '#909090',
			secondary: '#171717',
			primary: '#fafafa',
			primary_foreground: '#171717',
			sidebar: '#0a0a0a',
			sidebar_accent: '#50505066',
			popover: '#141414',
			progress_bar: '#f5f5f5',
			table_hover: '#50505033'
		}
	},
	{
		id: 'nord',
		name: 'Nord',
		file: 'nord.json',
		colors: {
			background: '#2e3440',
			foreground: '#d8dee9',
			border: '#4c566a66',
			muted: '#434c5e',
			muted_foreground: '#a0a8b6',
			secondary: '#3b4252',
			primary: '#88c0d0',
			primary_foreground: '#2e3440',
			sidebar: '#2e3440',
			sidebar_accent: '#4c566a66',
			popover: '#3b4252',
			progress_bar: '#88c0d0',
			table_hover: '#4c566a66'
		}
	},
	{
		id: 'gruvbox',
		name: 'Gruvbox',
		file: 'gruvbox/dark.json',
		colors: {
			background: '#282828',
			foreground: '#ebdbb2',
			border: '#665c5466',
			muted: '#3c3836',
			muted_foreground: '#a89984',
			secondary: '#32302f',
			primary: '#fe8019',
			primary_foreground: '#282828',
			sidebar: '#282828',
			sidebar_accent: '#665c5466',
			popover: '#32302f',
			progress_bar: '#fe8019',
			table_hover: '#50494566'
		}
	},
	{
		id: 'rose-pine',
		name: 'Rosé Pine',
		file: 'rose-pine/main.json',
		colors: {
			background: '#191724',
			foreground: '#e0def4',
			border: '#524f6766',
			muted: '#403d52',
			muted_foreground: '#908caa',
			secondary: '#1f1d2e',
			primary: '#c4a7e7',
			primary_foreground: '#191724',
			sidebar: '#191724',
			sidebar_accent: '#524f6766',
			popover: '#26233a',
			progress_bar: '#c4a7e7',
			table_hover: '#403d5266'
		}
	},
	{
		id: 'solarized',
		name: 'Solarized',
		file: 'solarized/dark.json',
		colors: {
			background: '#002b36',
			foreground: '#93a1a1',
			border: '#586e7566',
			muted: '#1f4751',
			muted_foreground: '#839496',
			secondary: '#073642',
			primary: '#268bd2',
			primary_foreground: '#002b36',
			sidebar: '#002b36',
			sidebar_accent: '#586e7566',
			popover: '#073642',
			progress_bar: '#268bd2',
			table_hover: '#586e7566'
		}
	},
	{
		id: 'catppuccin',
		name: 'Catppuccin Mocha',
		file: 'catppuccin/mocha.json',
		colors: {
			background: '#1e1e2e',
			foreground: '#cdd6f4',
			border: '#585b7066',
			muted: '#45475a',
			muted_foreground: '#a6adc8',
			secondary: '#313244',
			primary: '#cba6f7',
			primary_foreground: '#11111b',
			sidebar: '#1e1e2e',
			sidebar_accent: '#585b7066',
			popover: '#181825',
			progress_bar: '#cba6f7',
			table_hover: '#45475a66'
		}
	}
];

/** The tokens as CSS variables for `.am`; the stylesheet only ever reads these. */
export function paletteVars(colors: Palette): Record<string, string> {
	const vars: Record<string, string> = {
		'--bg': colors.background,
		'--ink': colors.foreground,
		'--line': colors.border,
		'--chip': colors.muted,
		'--soft': colors.muted_foreground,
		'--surface': colors.secondary,
		'--accent': colors.primary,
		'--on-accent': colors.primary_foreground,
		'--side': colors.sidebar,
		'--side-on': colors.sidebar_accent,
		'--pop': colors.popover,
		'--bar': colors.progress_bar,
		'--hover': colors.table_hover
	};
	const optional: [keyof Palette, string][] = [
		['sidebar_border', '--side-line'],
		['title_bar_border', '--title-line'],
		['table_head', '--head'],
		['table_head_foreground', '--head-ink'],
		['table_row_border', '--row-line'],
		['table_active', '--active'],
		['table_active_border', '--active-line']
	];
	for (const [token, name] of optional) if (colors[token]) vars[name] = colors[token];
	return vars;
}
