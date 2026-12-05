import '@/components/landing/landing.css';
import { AppWindow } from '@/components/app-mock/AppWindow';
import { LibraryCrop, SessionCrop, ThemeCrop, VideoCrop } from '@/components/app-mock/Crops';
import { Icon } from '@/components/app-mock/icons';
import { PlayerProvider, usePlayer } from '@/components/app-mock/player';
import { useDownload, type DownloadState } from '@/lib/releases-hook';
import { osLabel, kindLabel, megabytes } from '@/lib/releases';
import { Link } from '@tanstack/react-router';
import { useEffect, useRef, useState, type ReactNode } from 'react';

const REPO = 'https://github.com/Venipa/maple';
const DESKTOP = `${REPO}/blob/master/apps/desktop`;

export function Landing() {
	const download = useDownload();
	const root = useRef<HTMLDivElement>(null);

	// Entrance of every section's parts; without script, or with reduced motion, everything is simply there.
	useEffect(() => {
		const host = root.current;
		if (!host) return;
		if (matchMedia('(prefers-reduced-motion: reduce)').matches) {
			host.querySelectorAll('video').forEach((video) => video.pause()); // the poster stays
			return;
		}
		host.dataset.motion = '';
		const seen = new IntersectionObserver(
			(entries) => entries.forEach((entry) => entry.isIntersecting && (entry.target.classList.add('in'), seen.unobserve(entry.target))),
			{ rootMargin: '0px 0px -8% 0px' }
		);
		host.querySelectorAll('[data-r]').forEach((node) => seen.observe(node));
		return () => seen.disconnect();
	}, []);

	return (
		<div className="ml" ref={root}>
			<PlayerProvider>
				<Nav download={download} />
				<main>
					<Hero download={download} />
					<Videos />
					<Library />
					<Sessions />
					<Themes />
					<Satie />
					<Board />
					<Steps download={download} />
					<Faq />
				</main>
				<Footer />
			</PlayerProvider>
		</div>
	);
}

function Nav({ download }: { download: DownloadState }) {
	return (
		<header className="ml-nav">
			<a href="/" className="ml-brand">
				<img src="/maple-mark.svg" alt="" width={24} height={24} />
				Maple
			</a>
			<nav aria-label="Main">
				<a href="/docs">Docs</a>
				<Link to="/themes">Themes</Link>
				<Link to="/changelog">Changelog</Link>
				<Link to="/faq">FAQ</Link>
				<a href={REPO}>GitHub</a>
			</nav>
			<a className="ml-btn small" href={download.href}>
				Download
			</a>
		</header>
	);
}

/** One button for the visitor's own system, a quiet line of the rest. */
function DownloadButton({ download }: { download: DownloadState }) {
	const linux = download.visitor?.os === 'linux';
	return (
		<div className="ml-dl" id="download">
			<a className="ml-btn" href={download.href}>
				<span>{download.label}</span>
				{download.detail && <small>{download.detail}</small>}
			</a>
			<p className="ml-quiet">
				{download.others.length > 0 ? (
					<>
						Also{' '}
						{download.others.map((file) => (
							<span key={file.name}>
								<a href={file.url}>{`${osLabel[file.os]} ${file.arch} ${kindLabel[file.kind].toLowerCase()} (${megabytes(file.size)})`}</a>
								{' · '}
							</span>
						))}
					</>
				) : (
					<>Windows x64 and macOS Apple silicon · </>
				)}
				{linux && (
					<>
						<a href={`${DESKTOP}#nix`}>Linux with Nix</a>
						{' · '}
					</>
				)}
				<a href={download.page}>All releases</a>
			</p>
		</div>
	);
}

function PlayLink() {
	const player = usePlayer();
	return (
		<button type="button" className="ml-link" onClick={player.toggle}>
			<Icon name={player.playing ? 'pause' : 'play'} />
			{player.playing ? 'Pause the piano' : 'Play a track in the window'}
		</button>
	);
}

function Hero({ download }: { download: DownloadState }) {
	return (
		<section className="ml-hero" aria-labelledby="top">
			<h1 id="top">
				YouTube Music and your files, together.
			</h1>
			<div className="ml-hero-side">
				<p className="ml-lead">
					Maple is a free desktop player for Windows, macOS and Linux, written in Rust, with no browser inside. Synced lyrics, music videos, listening sessions and themes.
				</p>
				<DownloadButton download={download} />
				<PlayLink />
			</div>
			<div className="ml-hero-app">
				<AppWindow />
				<p className="ml-caption">
					Gymnopédie No. 1 has no words, so Maple lights it a phrase of four bars at a time. Songs with lyrics light line by line, and word by word where the file is timed that way.
				</p>
			</div>
		</section>
	);
}

function Reveal({ children, className = '', delay = 0 }: { children: ReactNode; className?: string; delay?: number }) {
	return (
		<div data-r className={className} style={{ '--d': `${delay}ms` } as React.CSSProperties}>
			{children}
		</div>
	);
}

function Videos() {
	return (
		<section className="ml-sec ml-videos" aria-labelledby="videos">
			<Reveal className="ml-bleed-left">
				<VideoCrop />
			</Reveal>
			<div className="ml-card" data-r style={{ '--d': '90ms' } as React.CSSProperties}>
				<h2 id="videos">Switch a song to its video.</h2>
				<p>Turn music videos on in Settings, then flip Song or Video above the cover. Maple remembers the choice for the next songs and after a restart.</p>
				<p className="ml-note">Signed-in accounts, on Windows and macOS.</p>
				<a href="/docs/settings" className="ml-btn card">Playback settings</a>
			</div>
		</section>
	);
}

function Library() {
	return (
		<section className="ml-sec ml-library" aria-labelledby="library">
			<div className="ml-copy">
				<Reveal>
					<h2 id="library">One list for files and YouTube Music.</h2>
				</Reveal>
				<Reveal delay={80}>
					<p>
						Add your music folders and Maple scans them, subfolders included: MP3, FLAC, M4A, AAC, OGG, Opus, WAV and more. Songs from your account sit beside them, and the All, Songs and Videos chips narrow the list.
					</p>
				</Reveal>
				<Reveal delay={160}>
					<p>Covers and lyrics come from the files and the folders next to them, so a local track looks like any other.</p>
				</Reveal>
			</div>
			<Reveal className="ml-bleed-right" delay={120}>
				<LibraryCrop />
			</Reveal>
		</section>
	);
}

function Sessions() {
	return (
		<section className="ml-sec ml-sessions" aria-labelledby="sessions">
			<Reveal className="ml-narrow">
				<SessionCrop />
			</Reveal>
			<div className="ml-copy">
				<Reveal>
					<h2 id="sessions">Listen together, in step.</h2>
				</Reveal>
				<Reveal delay={80}>
					<p>Start a Session from the player bar and share the six-digit code. When anyone plays, pauses or seeks, it happens for everyone.</p>
				</Reveal>
				<Reveal delay={160}>
					<p>Everyone signs in to YouTube Music, and local files are never shared. You can point Sessions at your own server instead of the official one.</p>
				</Reveal>
			</div>
		</section>
	);
}

function Themes() {
	return (
		<section className="ml-sec ml-themes" aria-labelledby="themes">
			<div className="ml-themes-head">
				<Reveal>
					<h2 id="themes">Themes are plain JSON files.</h2>
				</Reveal>
				<Reveal delay={80}>
					<p>
						Drop one in the themes folder and it applies as soon as you save. Browse what the community shared, and install it from inside Maple after a preview.
					</p>
					<Link to="/themes" className="ml-link">Browse the themes</Link>
				</Reveal>
			</div>
			<Reveal delay={120}>
				<ThemeCrop />
			</Reveal>
		</section>
	);
}

const tiles = [
	{ id: 'eq', title: 'Equalizer', line: 'Simple presets, or up to 20 filters.' },
	{ id: 'head', title: 'What else it does', line: '' },
	{ id: 'keys', title: 'Keyboard first', line: 'Space plays and pauses.' },
	{ id: 'status', title: 'Discord Rich Presence', line: 'Can clear itself after a pause.' },
	{ id: 'gapless', title: 'Gapless', line: 'Albums play through with no gap.' },
	{ id: 'sleep', title: 'Sleep timer', line: 'Stops the music for you.' },
	{ id: 'langs', title: 'Languages', line: 'The app speaks 18 languages, some more complete than others.' },
	{ id: 'scrobble', title: 'Scrobbling', line: 'Every play goes to the services you link.' }
];

const pictures = [
	{ src: '/satie-studio.webp', w: 900, h: 1168, alt: 'Erik Satie in a studio portrait', caption: 'Erik Satie, photographed by P. Delbo' },
	{ src: '/satie-1900.webp', w: 700, h: 1060, alt: 'Erik Satie around 1900', caption: 'Erik Satie, around 1900' },
	{ src: '/satie-1909.webp', w: 660, h: 944, alt: 'Erik Satie in 1909', caption: 'Erik Satie in 1909' }
];

function Satie() {
	return (
		<section className="ml-sec ml-satie" aria-labelledby="satie">
			<Reveal className="p1">
				<img src={pictures[0].src} width={pictures[0].w} height={pictures[0].h} alt={pictures[0].alt} loading="lazy" />
				<span>{pictures[0].caption}</span>
			</Reveal>
			<div className="ml-copy">
				<Reveal>
					<h2 id="satie">The piece in the window is from 1888.</h2>
				</Reveal>
				<Reveal delay={80}>
					<p>
						Satie wrote his Gymnopédies the year the Eiffel Tower began to rise, so the score belongs to everyone, and so does the recording this page plays. Maple plays what you own and what your account streams; for a page that anyone can open, old music is the honest choice.
					</p>
				</Reveal>
			</div>
			<Reveal className="p2">
				<video src="/piano-action.webm" poster="/piano-action-poster.webp" muted loop playsInline autoPlay width={854} height={480} aria-label="The action of a grand piano in slow motion" />
				<span>The action of a grand piano, in slow motion</span>
			</Reveal>
			<Reveal className="p3">
				<img src={pictures[1].src} width={pictures[1].w} height={pictures[1].h} alt={pictures[1].alt} loading="lazy" />
				<span>{pictures[1].caption}</span>
			</Reveal>
			<Reveal className="p4">
				<img src={pictures[2].src} width={pictures[2].w} height={pictures[2].h} alt={pictures[2].alt} loading="lazy" />
				<span>{pictures[2].caption}</span>
			</Reveal>
		</section>
	);
}

function Board() {
	return (
		<section className="ml-sec ml-board" aria-labelledby="board">
			<div className="ml-tiles">
				{tiles.map((tile, index) => (
					<div key={tile.id} className={`ml-tile ${tile.id}`} data-r style={{ '--d': `${(index % 4) * 70}ms` } as React.CSSProperties}>
						{tile.id === 'head' ? (
							<h2 id="board">{tile.title}</h2>
						) : (
							<>
								<div className="art" aria-hidden="true">
									<Art id={tile.id} />
								</div>
								<h3>{tile.title}</h3>
								<p>{tile.line}</p>
							</>
						)}
					</div>
				))}
			</div>
		</section>
	);
}

/** One enlarged, cropped element of the app per tile. */
function Art({ id }: { id: string }) {
	switch (id) {
		case 'eq':
			return (
				<div className="eq">
					{[40, 62, 30, 74, 52, 20, 66, 44].map((at, index) => (
						<i key={index} style={{ '--at': `${at}%` } as React.CSSProperties}><u /></i>
					))}
				</div>
			);
		case 'keys':
			return (
				<div className="keys">
					<kbd>Space</kbd>
					<kbd>F</kbd>
				</div>
			);
		case 'status':
			return (
				<svg className="status" viewBox="0 0 300 70" role="presentation"><text x="0" y="52" fontSize="52">Connected</text></svg>
			);
		case 'gapless':
			return <div className="toggle"><u /></div>;
		case 'sleep':
			return (
				<svg className="slider" viewBox="0 0 400 60" role="presentation">
					<rect x="0" y="26" width="250" height="8" rx="4" />
					<circle cx="90" cy="30" r="15" />
					<text x="280" y="42" fontSize="34">30 min</text>
				</svg>
			);
		case 'langs':
			return (
				<svg className="fig" viewBox="0 0 300 150"><text x="300" y="130" textAnchor="end" fontSize="170" textLength="260" lengthAdjust="spacingAndGlyphs">18</text></svg>
			);
		default:
			return (
				<svg className="serv" viewBox="0 0 600 330" role="presentation">
					{['Last.fm', 'Libre.fm', 'ListenBrainz', 'Maloja'].map((name, index) => (
						<text key={name} x="0" y={74 + index * 78} fontSize="76" className={index === 1 ? 'lit' : ''}>{name}</text>
					))}
				</svg>
			);
	}
}

function CopyButton({ text }: { text: string }) {
	const [done, setDone] = useState(false);
	return (
		<button
			type="button"
			className="ml-copy-btn"
			onClick={() => {
				void navigator.clipboard.writeText(text).then(() => {
					setDone(true);
					setTimeout(() => setDone(false), 1600);
				});
			}}
		>
			{done ? 'Copied' : 'Copy'}
		</button>
	);
}

const QUARANTINE = 'xattr -dr com.apple.quarantine /Applications/Maple.app';

function Steps({ download }: { download: DownloadState }) {
	return (
		<section className="ml-sec ml-steps" id="steps" aria-labelledby="install">
			<h2 id="install">Three steps to a first song.</h2>
			<ol>
				<li data-r>
					<p className="say">First, install it.</p>
					<div className="call">
						<DownloadButton download={download} />
					</div>
					<div className="resp">
						<p>On macOS, open the disk image, drag Maple to Applications, then clear the quarantine flag once.</p>
						<div className="code">
							<pre><code>{QUARANTINE}</code></pre>
							<CopyButton text={QUARANTINE} />
						</div>
					</div>
				</li>
				<li data-r>
					<p className="say">Then, point it at your music.</p>
					<div className="call field">
						<span>Settings, Account, Music folders</span>
						<b>D:\Music</b>
					</div>
					<div className="resp">
						<LibraryCrop />
					</div>
				</li>
				<li data-r>
					<p className="say">Finally, make it yours.</p>
					<div className="call field">
						<span>Settings, Appearance, Theme</span>
						<b>Catppuccin Mocha</b>
					</div>
					<div className="resp wide">
						<ThemeCrop />
					</div>
				</li>
			</ol>
		</section>
	);
}

const answers = [
	['Is Maple free?', 'Yes. It is free software under the GNU GPL, version 3 or later. YouTube Music Premium is only needed for the higher audio qualities and for downloads.'],
	['Do I need a YouTube Music account?', 'No. You can sign in with a Google login window or pasted cookies, use guest mode, or play only the files on your computer.'],
	['What is it built with?', 'It is a native app written in Rust, with no Chromium or web view behind it.'],
	['Can it download or rip music?', 'No, and it never will. Maple is a player. It will not export streams or work around a subscription.'],
	['Which systems does it run on?', 'There is a Windows installer and a portable exe for x64, and a macOS disk image for Apple silicon. On Linux, install it with the Nix flake.'],
	['Where do lyrics come from?', 'From online services, or from a .lrc or .ttml file beside the track, or from its tags. Timed TTML lights word by word.']
];

function Faq() {
	return (
		<section className="ml-sec ml-faq" aria-labelledby="faq">
			<div className="row head">
				<h2 id="faq">Questions</h2>
				<span />
			</div>
			{answers.map(([question, answer]) => (
				<div key={question} className="row" data-r>
					<h3>{question}</h3>
					<p>{answer}</p>
				</div>
			))}
			<div className="row">
				<span />
				<p><Link to="/faq" className="ml-link">More answers in the FAQ</Link></p>
			</div>
		</section>
	);
}

function Footer() {
	return (
		<footer className="ml-foot">
			<div className="cols">
				<div>
					<b>Maple</b>
					<span>A free desktop player for YouTube Music and your own music files.</span>
				</div>
				<div>
					<b>Learn</b>
					<a href="/docs">Docs</a>
					<Link to="/faq">FAQ</Link>
					<Link to="/changelog">Changelog</Link>
					<Link to="/themes">Themes</Link>
				</div>
				<div>
					<b>Project</b>
					<a href={REPO}>GitHub</a>
					<a href={`${REPO}/issues`}>Issues</a>
					<a href={`${REPO}/releases`}>Releases</a>
					<a href={`${DESKTOP}/COPYING`}>GPL-3.0-or-later</a>
				</div>
				<div>
					<b>Credits</b>
					<span>
						The piano is Gymnopédie No. 1 by Erik Satie (1888), played by Robin Alciatore, public domain, from{' '}
						<a href="https://commons.wikimedia.org/wiki/File:Erik_Satie_-_gymnopedies_-_la_1_ere._lent_et_douloureux.ogg">Wikimedia Commons</a>. The covers are public domain paintings from Wikimedia Commons. Portraits of Erik Satie: P. Delbo (public domain), Life (public domain) and an unknown photographer (public domain), all via Wikimedia Commons. The piano action clip is by Викидим, CC BY-SA 4.0, via{' '}
						<a href="https://commons.wikimedia.org/wiki/File:Grand_piano_action_in_slow_motion.webm">Wikimedia Commons</a>.
					</span>
				</div>
			</div>
			<svg className="ml-word" viewBox="0 0 1000 350" role="img" aria-label="Maple">
				<text x="-6" y="262" fontSize="360" textLength="1004" lengthAdjust="spacingAndGlyphs">Maple</text>
			</svg>
			<p className="legal">Maple is an unofficial client and is not affiliated with, endorsed by or sponsored by Google or YouTube.</p>
		</footer>
	);
}
