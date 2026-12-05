import type { CSSProperties } from 'react';
import { Frame, LibraryList, Cover } from './AppWindow';
import { albums, rows } from './data';
import { Icon } from './icons';

/** The video view of a YouTube Music song: Song and Video toggle, the picture, the queue beside it. */
export function VideoCrop() {
	return (
		<Frame width={48} className="am-crop" label="The Maple video view: a music video playing with the Song and Video switch and the up-next queue beside it.">
			<div className="am-video">
				<div className="am-stage">
					<img src="/artist-debussy.webp" alt="" />
					<div className="am-modes"><span>Song</span><span className="on">Video</span></div>
					<div className="am-vbar">
						<span className="am-play"><Icon name="pause" /></span>
						<span>1:48</span>
						<div className="am-track" style={{ '--at': '34%' } as CSSProperties}><u /></div>
						<span>5:12</span>
					</div>
				</div>
				<div className="am-next">
					<b>Up next</b>
					{rows.filter((row) => row.video || row.source === 'youtube').slice(0, 4).map((row) => (
						<div key={row.title} className="am-q">
							<Cover album={row.album} />
							<div><b>{row.title}</b><span>{row.artist}</span></div>
						</div>
					))}
				</div>
			</div>
		</Frame>
	);
}

export function LibraryCrop() {
	return (
		<Frame width={46} className="am-crop" label="The Maple library with the All, Songs and Videos chips, listing songs from YouTube Music and from your own files side by side.">
			<LibraryList />
		</Frame>
	);
}

const members = [
	['Y', 'You', 'Host'],
	['M', 'Mika', ''],
	['J', 'Jun', '']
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
						<span>{role || 'Listening'}</span>
					</div>
				))}
				<div className="am-actions"><span>Leave Session</span></div>
			</div>
		</Frame>
	);
}

const themes = [
	{ name: 'Maple dark', bg: '#2a1d20', side: '#1d1315', ink: '#fbefe9', soft: '#b9a19a', accent: '#e2483f' },
	{ name: 'Maple light', bg: '#fff8f2', side: '#ffeadc', ink: '#2b1b1d', soft: '#8a6a62', accent: '#e2483f' },
	{ name: 'Fjord', bg: '#2e3440', side: '#272c36', ink: '#eceff4', soft: '#a7b0c0', accent: '#88c0d0' },
	{ name: 'Catppuccin Mocha', bg: '#1e1e2e', side: '#181825', ink: '#cdd6f4', soft: '#a6adc8', accent: '#fab387' }
];

export function ThemeCrop() {
	return (
		<Frame width={44} className="am-crop am-themes" label="Four themes of the same Maple window side by side: Maple dark, Maple light, Fjord and Catppuccin Mocha.">
			{themes.map((theme) => (
				<div
					key={theme.name}
					className="am-mini"
					style={{ '--t-bg': theme.bg, '--t-side': theme.side, '--t-ink': theme.ink, '--t-soft': theme.soft, '--t-accent': theme.accent } as CSSProperties}
				>
					<div className="side"><i /><i /><i /></div>
					<div className="main">
						<img src={albums.gymnopedies.cover} alt="" />
						<div className="lines"><b /><i /><i /></div>
					</div>
					<div className="bar"><u /><s /></div>
					<span className="name">{theme.name}</span>
				</div>
			))}
		</Frame>
	);
}
