import './app-mock.css';
import type { CSSProperties, ReactNode } from 'react';
import { playlists, rows, sourceLabel, type Row } from './data';
import { Icon, type IconName } from './icons';
import { paletteVars, THEMES, type Palette } from './palettes';

const MAPLE_DARK = THEMES[0].colors;

/** Everything in the mock is laid out in em; `width` em fill the box, so a crop is a smaller number. */
export function Frame({
	width,
	children,
	className = '',
	label,
	colors = MAPLE_DARK
}: {
	width: number;
	children: ReactNode;
	className?: string;
	label: string;
	colors?: Palette;
}) {
	return (
		<div className={`am-box ${className}`} role="img" aria-label={label} data-ui>
			<div className="am" style={{ '--w': width, ...paletteVars(colors) } as CSSProperties} aria-hidden="true">
				{children}
			</div>
		</div>
	);
}

/** The app's empty-cover tile: Maple shows no album art it does not have. */
export function Tile({ className = '' }: { className?: string }) {
	return (
		<span className={`am-tile ${className}`}>
			<Icon name="music" />
		</span>
	);
}

const nav: [IconName, string][] = [
	['home', 'Home'],
	['compass', 'Explore'],
	['library', 'Library']
];

export function Sidebar({ on = 'Library' }: { on?: string }) {
	return (
		<div className="am-side">
			<div className="am-brand">
				<img src="/maple-mark.svg" alt="" />
				Maple
			</div>
			{nav.map(([icon, label]) => (
				<div key={label} className={`am-nav${label === on ? ' on' : ''}`}>
					<Icon name={icon} />
					{label}
				</div>
			))}
			<div className="am-group">Playlists</div>
			{playlists.map((name) => (
				<div key={name} className="am-nav small">
					{name}
				</div>
			))}
		</div>
	);
}

/** The player bar: like and dislike sit beside the transport as one pair. */
export function PlayerBar({ now }: { now: Row }) {
	return (
		<div className="am-bar">
			<div className="am-now">
				<Tile />
				<div>
					<b>{now.title}</b>
					<span>{now.artist}</span>
				</div>
			</div>
			<div className="am-center">
				<div className="am-transport">
					<span className="am-ico mute"><Icon name="shuffle" /></span>
					<span className="am-ico"><Icon name="back" /></span>
					<span className="am-play"><Icon name="pause" /></span>
					<span className="am-ico"><Icon name="next" /></span>
					<span className="am-ico mute"><Icon name="repeat" /></span>
					<span className="am-rate">
						<span className="am-ico"><Icon name="down" /></span>
						<span className="am-ico on"><Icon name="up" /></span>
					</span>
				</div>
				<div className="am-seek">
					<span>1:48</span>
					<div className="am-track" style={{ '--at': '44%' } as CSSProperties}><u /></div>
					<span>{now.length}</span>
				</div>
			</div>
			<div className="am-vol">
				<Icon name="volume" />
				<i><u /></i>
			</div>
		</div>
	);
}

export function Chips({ items, on }: { items: string[]; on: string }) {
	return (
		<div className="am-chips">
			{items.map((name) => (
				<span key={name} className={name === on ? 'on' : ''}>{name}</span>
			))}
		</div>
	);
}

/** One list for files and YouTube Music: each row names where its song comes from. */
export function LibraryList({ list = rows, chips = true, on = 'All', now }: { list?: Row[]; chips?: boolean; on?: string; now?: string }) {
	return (
		<div className="am-list">
			{chips && <Chips items={['All', 'Songs', 'Videos']} on={on} />}
			{list.map((row) => (
				<div key={row.title} className={`am-row${row.title === now ? ' now' : ''}`}>
					<Tile />
					<div>
						<b>{row.title}</b>
						<span>{row.artist}</span>
					</div>
					<em>{row.video ? 'Video' : 'Song'}</em>
					<span className="src">{sourceLabel[row.source]}</span>
					<span className="len">{row.length}</span>
				</div>
			))}
		</div>
	);
}

/** The window of the first screen, painted from one theme's real values. */
export function AppWindow({ colors, name }: { colors: Palette; name: string }) {
	const now = rows[1];
	return (
		<Frame
			width={60}
			className="am-hero"
			colors={colors}
			label={`The Maple window in the ${name} theme: a sidebar, the library listing songs from YouTube Music and from your own files, and the player bar with transport and the like and dislike pair.`}
		>
			<div className="am-win">
				<Sidebar on="Library" />
				<div className="am-main">
					<b className="am-h">Library</b>
					<LibraryList now={now.title} />
				</div>
				<PlayerBar now={now} />
			</div>
		</Frame>
	);
}
