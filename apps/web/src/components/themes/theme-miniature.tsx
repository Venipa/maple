/** The Maple window in a theme's colours as a few flat shapes, the same miniature the app draws on its theme cards. */
export function ThemeMiniature({ colors }: { colors: Record<string, string> }) {
	const panel = colors.sidebar === colors.background ? colors.secondary : colors.sidebar;
	const entries = [
		[8, 14, 22, 5],
		[8, 25, 16, 5],
		[8, 36, 19, 5]
	];
	return (
		<svg viewBox="0 0 148 94" aria-hidden="true" className="block h-auto w-full">
			<rect width="148" height="94" style={{ fill: colors.background }} />
			<rect width="38" height="94" style={{ fill: panel }} />
			{entries.map(([x, y, w, h], i) => (
				<rect key={i} x={x} y={y} width={w} height={h} rx={h / 2} style={{ fill: colors.foreground }} fillOpacity={i === 0 ? 0.4 : 0.2} />
			))}
			<rect x="45" y="14" width="34" height="5" rx="2.5" style={{ fill: colors.foreground }} fillOpacity="0.4" />
			{[45, 79, 113].map((x, i) => (
				<rect key={x} x={x} y="27" width="28" height="28" rx="3" style={{ fill: i === 0 ? colors.primary : colors.muted }} fillOpacity={i === 0 ? 0.9 : 1} />
			))}
			<rect x="45" y="66" width="96" height="14" rx="7" style={{ fill: panel }} />
			<rect x="50" y="70" width="6" height="6" rx="3" style={{ fill: colors.primary }} />
		</svg>
	);
}
