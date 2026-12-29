import { Fragment, type CSSProperties, type ReactNode } from 'react';
import { Cover, PlayerBar, Pills, Sidebar, TitleBar } from './AppWindow';
import { rows, type Row } from './data';
import { Icon } from './icons';

/*
 * The window's other screens, in the same markup as the home screen. What a state ends on is what the
 * markup shows by default; the landing's timeline only plays the way there.
 */

/** The window: title bar, sidebar, a screen, an optional panel on the right and the player bar. */
export function Window({
	on = '',
	panel,
	children,
	over,
	now = rows[1],
	play,
	clock
}: {
	on?: string;
	panel?: ReactNode;
	children: ReactNode;
	/** Dialogs, menus and toasts, above everything. */
	over?: ReactNode;
	now?: Row;
	play?: ReactNode;
	clock?: ReactNode;
}) {
	return (
		<div className={`am-win${panel ? ' has-panel' : ''}`}>
			<TitleBar />
			<Sidebar on={on} />
			{children}
			{panel}
			<PlayerBar now={now} play={play} clock={clock} />
			{over}
		</div>
	);
}

function Queue({ list, now }: { list: Row[]; now?: string }) {
	return (
		<>
			{list.map((row) => (
				<div key={row.title} className={`am-q${row.title === now ? ' now' : ''}`}>
					<Cover title={row.title} />
					<div>
						<b>{row.title}</b>
						<span>{row.artist}</span>
					</div>
					<span>{row.length}</span>
				</div>
			))}
		</>
	);
}

/** The right sidebar with the queue, as the app docks it beside a page. */
export function QueuePanel() {
	return (
		<div className="am-panel">
			<Pills items={['Up next', 'Lyrics', 'Related']} on="Up next" />
			<Queue list={rows.slice(1, 8)} now="Paper Boats" />
		</div>
	);
}

/** A file is marked with a note until it is uploaded, then with a checked cloud, as the app does. */
type Mark = 'file' | 'cloud' | 'upload';

function Songs({ list, mark = 'file', now }: { list: Row[]; mark?: Mark; now?: string }) {
	return (
		<div className="am-table am-songs">
			<div className="th">
				<span>#</span>
				<span />
				<span>Title</span>
				<span>Artist</span>
				<span className="r">Length</span>
			</div>
			{list.map((row, at) => (
				<div key={row.title} className={`tr ${row.source === 'local' ? 'file' : 'yt'}${row.title === now ? ' now' : ''}`} data-song={row.title}>
					<span>{at + 1}</span>
					<Cover title={row.title} />
					<b>
						{row.title}
						{row.source === 'local' && (
							<em className={`am-mark ${mark}`}>
								{mark !== 'cloud' && <Icon name="fileMusic" className="note" />}
								{mark !== 'file' && <Icon name="cloudCheck" className="cloud" />}
							</em>
						)}
					</b>
					<span>{row.artist}</span>
					<span className="r">{row.length}</span>
				</div>
			))}
		</div>
	);
}

const song = (title: string, artist = 'Harbor Lights', source: Row['source'] = 'youtube', length = '3:42'): Row => rows.find((row) => row.title === title) ?? { title, artist, source, length, album: '' };

/** The Library page: files and YouTube Music songs in one table. */
export function LibraryScreen() {
	const list = ['Low Tide', 'Paper Boats', 'Northern Line', 'Salt and Static', 'Window Seat', 'Long Way Round', 'Amber Hour', 'Second Wind'].map((title) => song(title));
	return (
		<div className="am-main am-page">
			<div className="am-bars">
				<Pills items={['Songs', 'Albums', 'Playlists', 'Artists', 'Subscriptions', 'Uploads']} on="Songs" />
				<Pills items={['All', 'YouTube Music', 'On this computer']} on="All" />
			</div>
			<Songs list={list} now="Paper Boats" />
		</div>
	);
}

/** The "Road trip" playlist in its finished order, then what a merge brings in. */
const roadTrip = ['Paper Boats', 'Second Wind', 'Amber Hour', 'Long Way Round', 'Window Seat', 'Salt and Static'].map((title) => song(title));
const arriving = [song('Northern Line'), song('Low Tide'), song('Glass Houses', 'Harbor Lights', 'youtube', '3:27')];

/** The playlist page. With `merged`, the songs of the other playlist are at its end; `online="switching"` holds both kinds, for the switch to online. */
export function PlaylistScreen({ mark, online, merged }: { mark?: Mark; online?: boolean | 'switching'; merged?: boolean }) {
	return (
		<div className="am-main am-page">
			<div className="am-plhead">
				<Cover title="Road trip" />
				<div>
					<div className="h1">Road trip</div>
					{online === 'switching' ? (
						<span className="kind stack">
							<span className="was">Playlist only in Maple</span>
							<span className="is">Playlist on YouTube Music</span>
						</span>
					) : (
						<span className="kind">{online ? 'Playlist on YouTube Music' : 'Playlist only in Maple'}</span>
					)}
					{merged ? (
						<span className="count stack">
							<span className="was">6 songs</span>
							<span className="is">9 songs</span>
						</span>
					) : (
						<span className="count">6 songs</span>
					)}
					<div className="acts">
						<span className="am-btn pri">
							<Icon name="play" />
							Play
						</span>
						<span className="am-btn">
							<Icon name="shuffle" />
							Shuffle
						</span>
					</div>
				</div>
			</div>
			<Songs list={merged ? [...roadTrip, ...arriving] : roadTrip} mark={mark} />
		</div>
	);
}

export function Toast({ children, className = '' }: { children: ReactNode; className?: string }) {
	return <div className={`am-toast ${className}`}>{children}</div>;
}

function Modal({ title, children, className = '' }: { title: string; children: ReactNode; className?: string }) {
	return (
		<div className={`am-over ${className}`}>
			<div className="am-modal">
				<div className="hdg">
					<div className="h2">{title}</div>
				</div>
				<span className="x">
					<Icon name="close" />
				</span>
				{children}
			</div>
		</div>
	);
}

function Toggle({ label, detail, id }: { label: string; detail: string; id: string }) {
	return (
		<div className="am-toggle" data-id={id}>
			<div>
				<b>{label}</b>
				<span>{detail}</span>
			</div>
			<em>
				<i />
				<u />
			</em>
		</div>
	);
}

export function EditDialog() {
	return (
		<Modal title="Edit playlist" className="edit">
			<div className="am-field">
				<b>Road trip</b>
			</div>
			<Toggle id="keep" label="Keep on YouTube Music" detail="So your phone has it too" />
			<Toggle id="upload" label="Upload my files too" detail="Only you can play them" />
			<div className="acts">
				<span className="am-btn">Cancel</span>
				<span className="am-btn pri">Save</span>
			</div>
		</Modal>
	);
}

/** The pinned playlist's menu with its "Merge with playlist…" submenu of the other playlists. */
export function MergeMenu() {
	return (
		<>
			<div className="am-menu first">
				<span>
					<Icon name="play" />
					Play
				</span>
				<span className="hi">
					<Icon name="listMusic" />
					Merge with playlist…
					<Icon name="chevronRight" />
				</span>
			</div>
			<div className="am-menu sub">
				{[
					['Focus', '94 songs'],
					['Road trip', '6 songs'],
					['Weekend', '23 songs']
				].map(([name, count]) => (
					<span key={name} className={name === 'Road trip' ? 'pick' : ''}>
						<Cover title={name} />
						<b>{name}</b>
						<em>{count}</em>
					</span>
				))}
			</div>
		</>
	);
}

export function MergeDialog() {
	return (
		<Modal title="Merge into “Road trip”?" className="merge">
			<dl className="am-tally">
				<div>
					<span>Songs that are added</span>
					<b>3</b>
				</div>
				<div>
					<span>Already there, skipped</span>
					<b>1</b>
				</div>
				<div>
					<span>“Road trip” then has</span>
					<b>9 songs</b>
				</div>
			</dl>
			<span className="am-note">Its cover and link go too. People you share it with lose it.</span>
			<div className="am-check">
				<em>
					<Icon name="check" />
				</em>
				<span>Delete “Night drive”. This cannot be undone.</span>
			</div>
			<div className="acts">
				<span className="am-btn">Cancel</span>
				<span className="am-btn pri go">Merge and delete</span>
			</div>
		</Modal>
	);
}

/** The made-up cover of "Paper Boats", large: flat shapes only. The video is the same scene, cut wider and moving. */
export function PaperBoats({ video }: { video?: boolean }) {
	return (
		<svg className={video ? 'am-video' : 'am-art'} viewBox={video ? '0 150 440 248' : '0 0 440 440'} preserveAspectRatio="xMidYMid slice">
			<rect width="440" height="440" fill="#f4a261" />
			<circle className="sun" cx="300" cy="140" r="58" fill="#fff3e0" />
			<path d="M0 244q60-58 130-40t110 4q50-44 110-28t90-6v96H0z" fill="#c9693f" />
			<path d="M0 262q90-26 190-6t250-14v198H0z" fill="#7d3f33" />
			<g className="water" stroke="#b96a4c" strokeWidth="5" strokeLinecap="round">
				<path d="M252 284h96M278 302h44M28 292h52M372 330h40M40 398h120M290 414h96M196 372h50" />
			</g>
			<g className="boat near">
				<path d="M92 346h168l-34 40h-100z" fill="#fff3e0" />
				<path d="M176 272l-58 74h58z" fill="#fff3e0" />
				<path d="M176 272l62 74h-62z" fill="#f1d3b0" />
			</g>
			<g className="boat far">
				<path d="M292 340h76l-16 18h-44z" fill="#f1d3b0" />
				<path d="M330 306l-26 34h26z" fill="#f1d3b0" />
				<path d="M330 306l28 34h-28z" fill="#e0b48c" />
			</g>
		</svg>
	);
}

const lyrics = [
	'Morning came in through the kitchen blinds',
	'We left the radio talking to the walls',
	'You drew a river on a paper map',
	'And every road we named was yours',
	'So hold the tide a little longer',
	'I am not ready for the shore',
	'Count the lamps along the harbour',
	'Till there is nothing left to count',
	'We were paper boats in the rain',
	'And the rain let us be'
];
/** The line the source times word by word. */
export const WORD_LINE = 6;

/** The expanded player: the Song and Video switch over the cover, and the queue or the lyrics beside it. */
export function PlayerScreen({ side, video }: { side: 'queue' | 'lyrics'; video?: boolean }) {
	return (
		<div className="am-main am-play" style={{ '--a': '#f4a261' } as CSSProperties}>
			<div className={`col left${video ? ' is-video' : ''}`}>
				<div className="am-switch">
					<i />
					<span>
						<u className="s">Song</u>
						<u className="s lit">Song</u>
					</span>
					<span>
						<u className="v">Video</u>
						<u className="v lit">Video</u>
					</span>
				</div>
				<div className="am-stage">
					<div className="cover">
						<PaperBoats />
					</div>
					<div className="movie">
						<PaperBoats video />
					</div>
				</div>
				<div className="cap">
					<b>Paper Boats</b>
					<span>Ines Marlow</span>
				</div>
			</div>
			<div className="col right">
				<div className="am-head">
					{['Up next', 'Lyrics', 'Related'].map((name) => (
						<span key={name} className={(side === 'queue' ? 'Up next' : 'Lyrics') === name ? 'on' : ''}>
							{name}
						</span>
					))}
				</div>
				{side === 'queue' ? (
					<div className="am-queue">
						<Queue list={rows.slice(1, 8)} now="Paper Boats" />
						<Queue list={rows.slice(0, 1)} />
					</div>
				) : (
					<div className="am-lyrics">
						<div className="roll">
							{lyrics.map((line, at) => (
								<span key={line} className={`ln${at === WORD_LINE ? ' cur' : ''}`}>
									{at === WORD_LINE
										? line.split(' ').map((word, n) => (
												<i key={n}>{word} </i>
											))
										: line}
								</span>
							))}
						</div>
					</div>
				)}
			</div>
		</div>
	);
}

const faces = [
	['#509bf5', 'Y', 'You'],
	['#af2896', 'M', 'Mika'],
	['#e8115b', 'N', 'Noor']
];

/** The dialog that shows a Session's six-digit code. */
export function CodeDialog() {
	return (
		<Modal title="Your Session code" className="code">
			<span className="am-note">Anyone signed in to YouTube Music can join with this code</span>
			<div className="am-code">
				{['482', '913'].map((group, half) => (
					<Fragment key={group}>
						{half === 1 && <s />}
						<span className="grp">
							{group.split('').map((digit, at) => (
								<i key={at} className={at === 0 ? 'f' : at === 2 ? 'l' : ''}>
									<b>{digit}</b>
								</i>
							))}
						</span>
					</Fragment>
				))}
			</div>
			<div className="acts">
				<span className="am-btn">Copy code</span>
				<span className="am-btn pri">Done</span>
			</div>
		</Modal>
	);
}

/** The Members panel a Session docks on the right. */
export function Members() {
	return (
		<div className="am-panel am-mem">
			<div className="hd">
				<b>Members</b>
			</div>
			<div className="faces">
				<div className="strip">
					{faces.map(([color, initial]) => (
						<i key={initial} className="fc" style={{ background: color }}>
							<b>{initial}</b>
						</i>
					))}
				</div>
				<span className="count">3 people in this Session</span>
				<div className="btns">
					<span>
						<Icon name="copy" />
						<b>Copy code</b>
					</span>
					<span>
						<Icon name="logout" />
						<b>End Session</b>
					</span>
				</div>
			</div>
			<div className="list">
				{faces.map(([color, initial, name], at) => (
					<div key={name} className={`m${at === 2 ? ' joined' : ''}`}>
						<i className="fc" style={{ background: color }}>
							<b>{initial}</b>
						</i>
						<b>{name}</b>
						{at === 0 && <em>Host</em>}
					</div>
				))}
			</div>
		</div>
	);
}

/** The Equalizer page in its Simple mode: the sound, the response curve and the bass and treble sliders. */
export function EqualizerScreen() {
	return (
		<div className="am-main am-page am-eq">
			<div className="top">
				<div className="h1">Equalizer</div>
				<span className="am-btn">Advanced</span>
			</div>
			<div className="pick">
				<span>Sound</span>
				<span className="am-btn">
					Bass boost
					<Icon name="chevronDown" />
				</span>
			</div>
			<div className="graph">
				<svg viewBox="0 0 800 240" preserveAspectRatio="none">
					<path className="grid" d="M0 40h800M0 120h800M0 200h800M160 0v240M320 0v240M480 0v240M640 0v240" />
					<g className="curve">
						<path d="M0 46C90 46 140 54 210 86S330 120 420 120S600 118 680 104S760 96 800 96" />
					</g>
				</svg>
			</div>
			{[
				['Bass', '+6 dB', '75%'],
				['Treble', '+2 dB', '58%']
			].map(([name, value, at]) => (
				<div key={name} className="tone" style={{ '--at': at } as CSSProperties}>
					<span>{name}</span>
					<div>
						<u />
						<s>
							<i />
						</s>
					</div>
					<span>{value}</span>
				</div>
			))}
		</div>
	);
}
