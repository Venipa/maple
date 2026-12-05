import './app-mock.css';
import type { CSSProperties, ReactNode } from 'react';
import { artOf, chips, picks, pinned, rows, shelf, tiles, type Row } from './data';
import { Icon, type IconName } from './icons';
import { paletteVars, THEMES, type Palette } from './palettes';

const MAPLE_DARK = THEMES[0].colors;

/** The size of the real window the mock is drawn from, in the app's own pixels: 1 em of the mock is 1 px of it. */
export const WINDOW = { width: 1422, height: 768 } as const;

/**
 * The drawn window without the image role: every length inside is in em, where 1em is one pixel of the real
 * app, and `width` pixels fill the box. A crop is a smaller number, so it keeps the real scale.
 */
export function Scaled({
	width,
	children,
	className = '',
	colors = MAPLE_DARK
}: {
	width: number;
	children: ReactNode;
	className?: string;
	colors?: Palette;
}) {
	return (
		<div className={`am-box ${className}`} data-ui>
			<div className="am" style={{ '--w': width, ...paletteVars(colors) } as CSSProperties} aria-hidden="true">
				{children}
			</div>
		</div>
	);
}

/** A drawn window that screen readers meet as one picture. */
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

/** A cover is two flat colours and one simple shape; the app shows no art it does not have. */
export function Cover({ title, className = '', heart }: { title: string; className?: string; heart?: boolean }) {
	const art = artOf(title);
	return (
		<i className={`am-cv ${className}`} data-shape={heart ? 'heart' : art.shape} style={{ '--a': art.a, '--b': art.b } as CSSProperties}>
			{heart ? <Icon name="heart" fill="currentColor" /> : art.shape === 'note' && <Icon name="music" />}
		</i>
	);
}

/** The app's pill bar: a rounded track holding pill buttons, the chosen one filled. */
export function Pills({ items, on, className = '' }: { items: string[]; on: string; className?: string }) {
	return (
		<div className={`am-tabs ${className}`}>
			{items.map((name) => (
				<span key={name} className={name === on ? 'on' : ''}>
					{name}
				</span>
			))}
		</div>
	);
}

/** The home screen's mood chips: loose pills on the page, no track. */
export function Chips({ on = 'All' }: { on?: string }) {
	return (
		<div className="am-chips">
			{chips.map((name) => (
				<span key={name} className={name === on ? 'on' : ''}>
					{name}
				</span>
			))}
		</div>
	);
}

const nav: [IconName, string][] = [
	['home', 'Home'],
	['compass', 'Explore'],
	['library', 'Library'],
	['monitor', 'On this computer'],
	['history', 'History']
];

export function TitleBar() {
	return (
		<div className="am-title">
			<div className="tl">
				<span className="ib tg"><Icon name="panelLeft" /></span>
				<span className="nv">
					<span className="ib dim"><Icon name="chevronLeft" /></span>
					<span className="ib dim"><Icon name="chevronRight" /></span>
					<span className="ib"><Icon name="refresh" /></span>
				</span>
			</div>
			<div className="am-search">
				<Icon name="search" />
				<span>Search songs, albums, artists</span>
				<kbd>Ctrl</kbd>
				<kbd>K</kbd>
			</div>
			<div className="tr">
				<i className="av"><b>M</b></i>
				<span className="ib pn"><Icon name="panelRight" /></span>
				<span className="wc"><Icon name="minus" /></span>
				<span className="wc"><Icon name="square" /></span>
				<span className="wc"><Icon name="close" /></span>
			</div>
		</div>
	);
}

export function Sidebar({ on = 'Home' }: { on?: string }) {
	return (
		<div className="am-side">
			{nav.map(([icon, label]) => (
				<div key={label} className={`am-nav${label === on ? ' on' : ''}`}>
					<Icon name={icon} />
					<span>{label}</span>
				</div>
			))}
			<div className="am-pinhead">
				<span>
					<Icon name="chevronDown" />
					<b>Pinned</b>
				</span>
				<Icon name="filter" />
			</div>
			{pinned.map((name) => (
				<div key={name} className="am-pin">
					<Cover title={name} />
					<div>
						<b>{name}</b>
						<span>Playlist</span>
					</div>
				</div>
			))}
		</div>
	);
}

/** The player bar: full width, glass over the page, a seek line on its top edge, like and dislike as one pair. */
export function PlayerBar({ now }: { now: Row }) {
	return (
		<div className="am-bar">
			<div className="seek" style={{ '--at': '44%' } as CSSProperties}><u /></div>
			<div className="now">
				<Cover title={now.title} />
				<div>
					<b>{now.title}</b>
					<span>{now.artist} · {now.album}</span>
				</div>
			</div>
			<div className="mid">
				<span className="ib sh"><Icon name="shuffle" /></span>
				<span className="ib"><Icon name="back" /></span>
				<span className="play"><Icon name="pause" /></span>
				<span className="ib"><Icon name="next" /></span>
				<span className="ib rp"><Icon name="repeat" /></span>
				<span className="rate">
					<span className="ib"><Icon name="down" /></span>
					<span className="ib on"><Icon name="up" fill="currentColor" /></span>
				</span>
			</div>
			<div className="end">
				<span className="clock">1:48 / {now.length}</span>
				<Icon name="volume" />
				<div className="vol"><u /><s /><i /></div>
				<Icon name="chevronUp" />
			</div>
		</div>
	);
}

/** The tiles under the greeting: the liked songs with a heart, the rest tinted by their cover. */
export function Tiles({ list = tiles }: { list?: typeof tiles }) {
	return (
		<div className="am-tiles">
			{list.map((tile) => (
				<div key={tile.title} className={`am-tile${tile.heart ? ' liked' : ''}`} style={{ '--a': artOf(tile.title).a } as CSSProperties}>
					<Cover title={tile.title} heart={tile.heart} />
					<div>
						<b>{tile.title}</b>
						<span>{tile.sub}</span>
					</div>
				</div>
			))}
		</div>
	);
}

function Head({ title }: { title: string }) {
	return (
		<div className="am-hd">
			<div className="h2">{title}</div>
			<span className="go">
				<span className="dim"><Icon name="chevronLeft" /></span>
				<span><Icon name="chevronRight" /></span>
			</span>
		</div>
	);
}

/** The home screen as the app opens it: mood chips, the greeting, tiles, Quick picks and a shelf. */
export function Home() {
	return (
		<div className="am-main am-home">
			<Chips />
			<div className="h1">Good evening</div>
			<Tiles />
			<Head title="Quick picks" />
			<div className="am-picks">
				{picks.map(([title, artist]) => (
					<div key={title} className="am-pick">
						<Cover title={title} />
						<div>
							<b>{title}</b>
							<span>Song · {artist}</span>
						</div>
					</div>
				))}
			</div>
			<Head title="From your library" />
			<div className="am-shelf">
				{shelf.map((title) => (
					<Cover key={title} title={title} />
				))}
			</div>
		</div>
	);
}

/** The whole window on the home screen, at the real 1422 by 768. */
export function HomeWindow({ now = rows[1] }: { now?: Row }) {
	return (
		<div className="am-win">
			<TitleBar />
			<Sidebar on="Home" />
			<Home />
			<PlayerBar now={now} />
		</div>
	);
}

/** The window of the first screen, painted from one theme's real values. */
export function AppWindow({ colors, name }: { colors: Palette; name: string }) {
	return (
		<Frame
			width={WINDOW.width}
			className="am-hero"
			colors={colors}
			label={`The Maple window in the ${name} theme: the home screen with the sidebar and pinned playlists, mood chips, a greeting, tiles, Quick picks and a shelf from your library, and the player bar with transport and the like and dislike pair.`}
		>
			<HomeWindow />
		</Frame>
	);
}
