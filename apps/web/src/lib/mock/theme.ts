/** Every colour token a Maple theme sets, in the order the palettes below list them. */
export const FIELDS = [
	'background',
	'foreground',
	'border',
	'muted',
	'overlay',
	'overlay_foreground',
	'muted_foreground',
	'secondary',
	'secondary_hover',
	'secondary_active',
	'primary',
	'primary_foreground',
	'primary_hover',
	'danger',
	'danger_foreground',
	'danger_hover',
	'popover',
	'popover_foreground',
	'progress_bar',
	'selection',
	'sidebar',
	'sidebar_accent',
	'sidebar_border',
	'title_bar_border',
	'table_head',
	'table_head_foreground',
	'table_row_border',
	'table_hover',
	'table_active',
	'table_active_border'
];

const dark =
	'0a0a0a fafafa 50505066 262626 0000008c fafafa 909090 171717 36363666 4d4d4d66 fafafa 171717 e5e5e5b3 7f1d1d fef2f2 8b2020b3 141414 fafafa f5f5f5 1d4ed8 0a0a0a 50505066 262626 262626 171717cc 8a8a8a 262626b3 3b3b3b66 1e40af33 1d4ed8';

/** The Dark theme's colours by token, which a theme file's missing tokens fall back to in Maple. */
export const darkColors: Record<string, string> = Object.fromEntries(dark.split(' ').map((color, at) => [FIELDS[at], `#${color}`]));
