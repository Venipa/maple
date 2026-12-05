import './app-mock.css';
import { useId, type CSSProperties, type ReactNode } from 'react';
import { albums, playlists, rows, type Row } from './data';
import { Icon, type IconName } from './icons';
import { clock, PHRASES, TRACK, usePlayer } from './player';
import { Spectrum } from './Spectrum';

/** Everything in the mock is laid out in em; `width` em fill the box, so a crop is a smaller number. */
export function Frame({ width, children, className = "", label, interactive = false }: { width: number; children: ReactNode; className?: string; label?: string; interactive?: boolean }) {
	return (
		<div className={`am-box ${className}`} role={interactive ? "group" : "img"} aria-label={label} data-ui>
			<div className="am" style={{ "--w": width } as CSSProperties} aria-hidden={interactive ? undefined : true}>
				{children}
			</div>
		</div>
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

/** The YouTube Music player bar: the like and dislike pair sits beside the transport as one control. */
export function PlayerBar() {
	const player = usePlayer();
	return (
		<div className="am-bar">
			<div className="am-now">
				<img src={TRACK.cover} alt="" />
				<div>
					<b>{TRACK.title}</b>
					<span>{TRACK.artist}</span>
				</div>
			</div>
			<div className="am-center">
				<div className="am-transport">
					<span className="am-ico mute"><Icon name="shuffle" /></span>
					<span className="am-ico"><Icon name="back" /></span>
					<button type="button" className="am-play" onClick={player.toggle} aria-label={player.playing ? 'Pause' : 'Play'} data-play>
						<Icon name={player.playing ? 'pause' : 'play'} />
					</button>
					<span className="am-ico"><Icon name="next" /></span>
					<span className="am-ico mute"><Icon name="repeat" /></span>
					<span className="am-rate">
						<span className="am-ico"><Icon name="down" /></span>
						<span className="am-ico on"><Icon name="up" /></span>
					</span>
				</div>
				<Seek />
			</div>
			<div className="am-vol">
				<Icon name="volume" />
				<i><u /></i>
			</div>
		</div>
	);
}

function Seek() {
	const player = usePlayer();
	const id = useId();
	return (
		<div className="am-seek">
			<span>{clock(player.time)}</span>
			<div className="am-track" style={{ "--at": `${(player.time / TRACK.length) * 100}%` } as CSSProperties}>
				<u />
				<input
					id={id}
					type="range"
					min={0}
					max={TRACK.length}
					step={0.5}
					value={player.time}
					aria-label="Seek"
					onChange={(event) => player.seek(Number(event.target.value))}
				/>
			</div>
			<span>{clock(TRACK.length)}</span>
		</div>
	);
}

/** Gymnopédie has no words, so the lyrics view lights the piece in phrases of four bars, a beat at a time. */
function Notes() {
	const { time } = usePlayer();
	let at = 0;
	PHRASES.forEach((start, index) => {
		if (time >= start) at = index;
	});
	const started = time >= PHRASES[0];
	const end = PHRASES[at + 1] ?? TRACK.length;
	const beats = Math.min(Math.floor(((time - PHRASES[at]) / (end - PHRASES[at])) * 12), 11);
	const window = PHRASES.slice(Math.max(at - 1, 0), Math.max(at - 1, 0) + 4);
	return (
		<ol className="am-lines">
			{window.map((start) => {
				const index = PHRASES.indexOf(start);
				const lit = started && index === at;
				return (
					<li key={start} className={lit ? 'lit' : index < at ? 'past' : ''} aria-current={lit || undefined}>
						<span>{`Bars ${index * 4 + 1} to ${index * 4 + 4}`}</span>
						<span className="am-beats">
							{Array.from({ length: 12 }, (_, beat) => (
								<i key={beat} className={lit && beat <= beats ? 'on' : ''} />
							))}
						</span>
					</li>
				);
			})}
		</ol>
	);
}

export function AppWindow() {
	return (
		<Frame width={60} interactive className="am-hero" label="The Maple window: a sidebar, the lyrics view lighting a piano piece phrase by phrase, and the player bar with transport and the like and dislike pair.">
			<div className="am-win">
				<Sidebar on="Library" />
				<div className="am-main">
					<Spectrum className="am-spectrum" />
					<div className="am-lyr">
						<div className="am-art">
							<img src={TRACK.cover} alt="" />
							<b>{TRACK.title}</b>
							<span>{TRACK.artist} · {TRACK.album}</span>
						</div>
						<Notes />
					</div>
				</div>
				<PlayerBar />
			</div>
		</Frame>
	);
}

export function Cover({ album, className }: { album: Row['album']; className?: string }) {
	return <img className={className} src={albums[album].cover} alt="" />;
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

export function LibraryList({ list = rows, chips = true, on = 'All' }: { list?: Row[]; chips?: boolean; on?: string }) {
	return (
		<div className="am-list">
			{chips && <Chips items={['All', 'Songs', 'Videos']} on={on} />}
			{list.map((row) => (
				<div key={row.title} className="am-row">
					<Cover album={row.album} />
					<div>
						<b>{row.title}</b>
						<span>{row.artist}</span>
					</div>
					<em>{row.video ? 'Video' : 'Song'}</em>
					<span className="src">{row.source === 'youtube' ? 'YouTube Music' : 'Your files'}</span>
					<span className="len">{row.length}</span>
				</div>
			))}
		</div>
	);
}
