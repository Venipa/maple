const tracks = [
	['Low Tide', 'Harbor Lights', '3:05'],
	['Paper Boats', 'Ines Marlow', '4:12'],
	['Northern Line', 'The Quiet Hours', '4:31'],
	['Salt and Static', 'Harbor Lights', '3:48'],
	['Window Seat', 'Ines Marlow', '3:17']
];

/**
 * A small stand-in for the Maple window painted in a theme's colours, with real text so
 * contrast shows. It is not the app, only enough of it to judge a palette. `fit` sizes the text to the
 * width it is given (the gallery and its dialog) instead of to the viewport.
 */
export function ThemeWindow({ colors, fit }: { colors: Record<string, string>; fit?: boolean }) {
	const c = colors;
	const side = c.sidebar === c.background ? c.secondary : c.sidebar;
	const frame = (
		<div
			data-ui
			className={`app flex aspect-[16/10] w-full flex-col overflow-hidden ${fit ? 'text-[clamp(8px,2.1cqw,15px)]' : 'text-[clamp(8px,1.3vw,13px)]'}`}
			style={{ background: c.background, color: c.foreground }}
		>
			<div className="flex flex-1 overflow-hidden">
				<div className="flex w-[22%] flex-col gap-[1.2em] p-[1.4em]" style={{ background: side, borderRight: `1px solid ${c.sidebar_border}` }}>
					<b>Maple</b>
					<div className="flex flex-col gap-[0.8em]">
						<span className="rounded-md px-[0.8em] py-[0.5em]" style={{ background: c.sidebar_accent }}>Home</span>
						<span className="px-[0.8em]" style={{ color: c.muted_foreground }}>Search</span>
						<span className="px-[0.8em]" style={{ color: c.muted_foreground }}>Library</span>
						<span className="px-[0.8em]" style={{ color: c.muted_foreground }}>Downloads</span>
					</div>
				</div>
				<div className="flex min-w-0 flex-1 flex-col gap-[1.2em] p-[1.6em]">
					<div className="flex items-center gap-[1.2em]">
						<div className="size-[5em] shrink-0 rounded-md" style={{ background: c.muted }} />
						<div className="flex min-w-0 flex-col gap-[0.3em]">
							<b className="text-[1.5em]">Nocturnes and airs</b>
							<span style={{ color: c.muted_foreground }}>Album, 12 songs</span>
							<span className="mt-[0.4em] w-fit rounded-full px-[1.2em] py-[0.4em]" style={{ background: c.primary, color: c.primary_foreground }}>Play</span>
						</div>
					</div>
					<div className="flex flex-col">
						<div className="flex px-[0.8em] py-[0.4em]" style={{ background: c.table_head, color: c.table_head_foreground }}>
							<span className="flex-1">Title</span>
							<span className="w-[4em] text-right">Time</span>
						</div>
						{tracks.map(([title, artist, time], i) => (
							<div
								key={title}
								className="flex items-center px-[0.8em] py-[0.5em]"
								style={{
									borderBottom: `1px solid ${c.table_row_border}`,
									background: i === 1 ? c.table_active : i === 3 ? c.table_hover : undefined
								}}
							>
								<span className="flex-1 truncate">
									{title} <span style={{ color: c.muted_foreground }}>{artist}</span>
								</span>
								<span className="w-[4em] text-right" style={{ color: c.muted_foreground }}>{time}</span>
							</div>
						))}
					</div>
				</div>
			</div>
			<div className="flex items-center gap-[1.2em] px-[1.4em] py-[0.9em]" style={{ background: c.popover, color: c.popover_foreground, borderTop: `1px solid ${c.border}` }}>
				<span className="w-[12em] truncate">Clair de lune</span>
				<div className="h-[0.35em] flex-1 rounded-full" style={{ background: c.muted }}>
					<div className="h-full w-[38%] rounded-full" style={{ background: c.progress_bar }} />
				</div>
				<span style={{ color: c.muted_foreground }}>1:54 / 5:02</span>
			</div>
		</div>
	);
	// With `fit` the text scales with the window's own width instead of the page's.
	return fit ? <div className="@container">{frame}</div> : frame;
}
