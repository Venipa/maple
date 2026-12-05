import type { CSSProperties } from 'react';
import { Chips, Cover, Frame, PlayerBar, Pills, Tiles } from './AppWindow';
import { artOf, rows, tiles, type Row } from './data';
import { Icon } from './icons';
import { paletteVars, THEMES } from './palettes';

/** The library's songs table: index, cover, title, artist, album and length, the playing row filled. */
function Table({ list, now }: { list: Row[]; now?: string }) {
	return (
		<div className="am-table">
			<div className="th">
				<span className="n">#</span>
				<span />
				<span>Title</span>
				<span>Artist</span>
				<span className="al">Album</span>
				<span className="r">Length</span>
			</div>
			{list.map((row, at) => (
				<div key={row.title} className={`tr${row.title === now ? ' now' : ''}`}>
					<span className="n">{at + 1}</span>
					<Cover title={row.title} />
					<b>{row.title}</b>
					<span>{row.artist}</span>
					<span className="al">{row.album}</span>
					<span className="r">{row.length}</span>
				</div>
			))}
		</div>
	);
}

/** The video view of a YouTube Music song: the expanded player with the Song and Video switch over the picture, the queue beside it. */
export function VideoCrop() {
	const queue = rows.slice(1, 6);
	const art = artOf('Paper Boats');
	return (
		<Frame width={830} className="am-crop am-vid" label="The Maple video view: a music video playing under the Song and Video switch, with the up-next queue beside it and the player bar below.">
			<div className="am-exp" style={{ '--a': art.a, '--b': art.b } as CSSProperties}>
				<div className="row">
					<div className="stage">
						<Pills items={['Song', 'Video']} on="Video" />
						<div className="pic" style={{ '--a': art.a, '--b': art.b } as CSSProperties}>
							<i className="sun" />
							<span className="fs"><Icon name="maximize" /></span>
						</div>
						<div className="cap">
							<b>Paper Boats</b>
							<span>Ines Marlow</span>
						</div>
					</div>
					<div className="queue">
						<Pills items={['Up next', 'Lyrics', 'Related']} on="Up next" />
						{queue.map((row, at) => (
							<div key={row.title} className={`am-q${at === 0 ? ' now' : ''}`}>
								<Cover title={row.title} />
								<div>
									<b>{row.title}</b>
									<span>{row.artist}</span>
								</div>
								<span>{row.length}</span>
							</div>
						))}
					</div>
				</div>
				<PlayerBar now={rows[1]} />
			</div>
		</Frame>
	);
}

/** The Library page: its pill tabs, the source filter and the songs table, files and YouTube Music in one list. */
export function LibraryCrop() {
	return (
		<Frame width={1100} className="am-crop am-lib-crop" label="The Maple Library page with its tabs and the All, YouTube Music and On this computer filter above one songs table that lists songs from files and from YouTube Music together.">
			<div className="am-lib">
				<div className="bars">
					<Pills items={['Songs', 'Albums', 'Playlists', 'Artists', 'Subscriptions', 'Uploads']} on="Songs" />
					<Pills items={['All', 'YouTube Music', 'On this computer']} on="All" />
				</div>
				<Table list={rows.slice(0, 7)} now="Paper Boats" />
			</div>
		</Frame>
	);
}

/** A few songs of a music folder as the library lists them, cut to the width of a column. */
export function FilesCrop() {
	return (
		<Frame width={400} className="am-crop am-files" label="Three songs from a music folder listed in the Maple library.">
			<div className="am-lib">
				<Table list={rows.filter((row) => row.source === 'local').slice(0, 3)} />
			</div>
		</Frame>
	);
}

const faces = [
	['#509bf5', 'Y', 'You'],
	['#af2896', 'M', 'Mika'],
	['#e8115b', 'J', 'Jun']
];

function Slots({ digits }: { digits: string }) {
	return (
		<span className="grp">
			{digits.split('').map((digit, at) => (
				<i key={at} className={at === 0 ? 'f' : at === digits.length - 1 ? 'l' : ''}>
					<b>{digit}</b>
				</i>
			))}
		</span>
	);
}

/** The Session code dialog over the dimmed page, and the Members panel with the people listening. */
export function SessionCrop() {
	return (
		<Frame width={700} className="am-crop am-ses-crop" label="The Maple Session code dialog showing a six-digit code, beside the Members panel listing the three people listening.">
			<div className="am-ses">
				<div className="back">
					<div className="ghost">
						<Chips />
						<Tiles list={tiles.slice(0, 4)} />
					</div>
					<div className="am-modal">
						<div className="hdg">
							<div className="h2">Your Session code</div>
							<div className="sub">Anyone signed in to YouTube Music can join with this code</div>
						</div>
						<span className="x"><Icon name="close" /></span>
						<div className="am-code">
							<Slots digits="482" />
							<s />
							<Slots digits="913" />
						</div>
						<div className="acts">
							<span className="am-btn">Copy code</span>
							<span className="am-btn pri">Done</span>
						</div>
					</div>
				</div>
				<div className="am-mem">
					<div className="hd"><b>Members</b></div>
					<div className="faces">
						<div className="strip">
							{faces.map(([color, initial]) => (
								<i key={initial} className="fc" style={{ background: color }}><b>{initial}</b></i>
							))}
						</div>
						<span className="count">3 people</span>
						<div className="btns">
							<span><Icon name="copy" /><b>Copy code</b></span>
							<span><Icon name="logout" /><b>End Session</b></span>
						</div>
					</div>
					<div className="list">
						{faces.map(([color, initial, name], at) => (
							<div key={name} className="m">
								<i className="fc" style={{ background: color }}><b>{initial}</b></i>
								<b>{name}</b>
								{at === 0 && <em>Host</em>}
							</div>
						))}
					</div>
				</div>
			</div>
		</Frame>
	);
}

const rect = ([x, y, w, h]: number[]): CSSProperties => ({ left: `${(x / 148) * 100}%`, top: `${(y / 94) * 100}%`, width: `${(w / 148) * 100}%`, height: `${(h / 94) * 100}%` });
const bar = (shape: number[], strength: number): CSSProperties => ({ ...rect(shape), background: `color-mix(in srgb, var(--ink) ${strength * 100}%, transparent)` });

/** Six of the bundled themes as the Appearance page draws them: the Maple window as a few flat shapes in each theme's own colours. */
export function ThemeCrop() {
	return (
		<Frame width={640} className="am-crop am-themes" label="Six bundled themes as theme cards: Maple dark, Nord, Gruvbox, Rosé Pine, Solarized and Catppuccin Mocha, each a miniature of the Maple window in its own colours.">
			<div className="am-cards">
				{THEMES.map((theme, at) => {
					const { colors } = theme;
					const panel = colors.sidebar === colors.background ? colors.secondary : colors.sidebar;
					return (
						<div key={theme.id} className={`am-card${at === 0 ? ' on' : ''}`}>
							<div className="am-thumb">
								<div className="mini" style={{ ...paletteVars(colors), '--panel': panel } as CSSProperties}>
									<span className="sd" />
									<span className="tl" style={bar([8, 14, 22, 5], 0.4)} />
									<span className="tl" style={bar([8, 25, 16, 5], 0.2)} />
									<span className="tl" style={bar([8, 36, 19, 5], 0.2)} />
									<span className="tl" style={bar([45, 14, 34, 5], 0.4)} />
									{[45, 79, 113].map((left, tile) => (
										<span key={left} className={`tn${tile === 0 ? ' a' : ''}`} style={rect([left, 27, 28, 28])} />
									))}
									<span className="pl" style={rect([45, 66, 96, 14])} />
									<span className="pp" style={rect([50, 70, 6, 6])} />
								</div>
							</div>
							<b>{theme.name}</b>
						</div>
					);
				})}
			</div>
		</Frame>
	);
}
