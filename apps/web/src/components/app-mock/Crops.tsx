import type { CSSProperties } from 'react';
import { Frame, LibraryList, Tile } from './AppWindow';
import { rows } from './data';
import { Icon } from './icons';
import { paletteVars, THEMES } from './palettes';

/** The video view of a YouTube Music song: Song and Video switch, the picture, the queue beside it. */
export function VideoCrop() {
	const queue = rows.filter((row) => row.source === 'youtube');
	return (
		<Frame width={48} className="am-crop am-vid" label="The Maple video view: a music video playing with the Song and Video switch above it and the up-next queue beside it.">
			<div className="am-video">
				<div className="am-stage">
					<Tile className="big" />
					<div className="am-modes"><span>Song</span><span className="on">Video</span></div>
					<div className="am-vbar">
						<span className="am-play"><Icon name="pause" /></span>
						<span>1:48</span>
						<div className="am-track" style={{ '--at': '44%' } as CSSProperties}><u /></div>
						<span>4:05</span>
					</div>
				</div>
				<div className="am-next">
					<b>Up next</b>
					{queue.map((row) => (
						<div key={row.title} className="am-q">
							<Tile />
							<div><b>{row.title}</b><span>{row.artist}</span></div>
						</div>
					))}
				</div>
			</div>
		</Frame>
	);
}

/** The music folder beside the library, each song marked with where it comes from. */
export function LibraryCrop() {
	const folders = [...new Set(rows.filter((row) => row.source === 'local').map((row) => row.artist))];
	return (
		<Frame width={64} className="am-crop am-lib" label="A music folder on disk beside the Maple library, where songs from your files and from YouTube Music sit in one list, each marked with its source.">
			<div className="am-sources">
				<div className="am-folders">
					<span className="am-sub">Music folders</span>
					<b>D:\Music</b>
					{folders.map((name) => <span key={name}>{name}</span>)}
				</div>
				<LibraryList list={rows.slice(0, 6)} chips={false} now="Paper Boats" />
			</div>
		</Frame>
	);
}

/** The first music folder of a new library, a few rows in. */
export function FilesCrop() {
	return (
		<Frame width={24} className="am-crop" label="Three songs from a music folder listed in the Maple library.">
			<LibraryList list={rows.filter((row) => row.source === 'local').slice(0, 3)} chips={false} />
		</Frame>
	);
}

const members = [
	['Y', 'You', 'Host'],
	['M', 'Mika', 'Listening'],
	['J', 'Jun', 'Listening']
];

export function SessionCrop() {
	return (
		<Frame width={30} className="am-crop" label="The Maple Session dialog showing a six-digit code and the three people listening.">
			<div className="am-session">
				<b className="am-h">Maple Session</b>
				<span className="am-sub">Share this code. Friends join with Join a Session.</span>
				<div className="am-code">{'482913'.split('').map((digit, index) => <i key={index}>{digit}</i>)}</div>
				{members.map(([initial, name, role]) => (
					<div key={name} className="am-member">
						<i>{initial}</i>
						<b>{name}</b>
						<span>{role}</span>
					</div>
				))}
				<div className="am-actions"><span>Leave Session</span></div>
			</div>
		</Frame>
	);
}

/** Six of the bundled themes, each drawn from its own file's values. */
export function ThemeCrop() {
	return (
		<Frame width={60} className="am-crop am-themes" label="The same Maple window in six bundled themes: Maple dark, Nord, Gruvbox, Rosé Pine, Solarized and Catppuccin Mocha.">
			{THEMES.map((theme) => (
				<div key={theme.id} className="am-mini" style={paletteVars(theme.colors) as CSSProperties}>
					<div className="side"><i /><i /><i /><i /></div>
					<div className="main">
						<Tile />
						<div className="lines"><b /><i /><i /><i /></div>
					</div>
					<div className="bar"><u /><s><em /></s></div>
					<span className="name">{theme.name}</span>
				</div>
			))}
		</Frame>
	);
}
