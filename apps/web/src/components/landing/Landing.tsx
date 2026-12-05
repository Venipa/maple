import '@/components/landing/landing.css';
import { AppWindow } from '@/components/app-mock/AppWindow';
import { FilesCrop, LibraryCrop, SessionCrop, ThemeCrop, VideoCrop } from '@/components/app-mock/Crops';
import { Icon } from '@/components/app-mock/icons';
import { THEMES, type ThemeId } from '@/components/app-mock/palettes';
import { SHOT_SIZE, SHOTS } from '@/components/landing/shots';
import { ScrollArea } from '@/components/ui/scroll-area';
import { useDownload, type DownloadState } from '@/lib/releases-hook';
import { osLabel, kindLabel, megabytes } from '@/lib/releases';
import { baseOptions } from '@/lib/layout.shared';
import { Link } from '@tanstack/react-router';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';

const REPO = 'https://github.com/Venipa/maple';
const DESKTOP = `${REPO}/blob/master/apps/desktop`;

export function Landing({ initial }: { initial?: DownloadState }) {
	const download = useDownload(initial);
	const root = useRef<HTMLDivElement>(null);

	// Each section's parts rise once as it enters. The hidden state exists only after this script has run,
	// so without script everything is simply there.
	useLayoutEffect(() => {
		const host = root.current;
		if (!host) return;
		const sections = Array.from(host.querySelectorAll('[data-s]'));
		document.documentElement.classList.add('ml-js');
		const seen = new IntersectionObserver(
			(entries) =>
				entries.forEach((entry) => {
					if (!entry.isIntersecting) return;
					entry.target.classList.add('in');
					seen.unobserve(entry.target);
				}),
			{ rootMargin: '0px 0px -8% 0px' }
		);
		sections.forEach((section) => {
			if (section.getBoundingClientRect().top < innerHeight * 0.92) section.classList.add('in');
			else seen.observe(section);
		});
		return () => {
			seen.disconnect();
			document.documentElement.classList.remove('ml-js');
		};
	}, []);

	// The header's Download is hidden on the landing until the hero's own button scrolls off screen, from the first paint on.
	useLayoutEffect(() => {
		const host = root.current;
		const button = host?.querySelector('.ml-hero .ml-dl .ml-btn');
		if (!host || !button) return;
		const set = (gone: boolean) => document.documentElement.toggleAttribute('data-hero-gone', gone);
		const box = button.getBoundingClientRect();
		set(box.bottom <= 0 || box.top >= innerHeight);
		const seen = new IntersectionObserver(([entry]) => set(!entry.isIntersecting));
		seen.observe(button);
		return () => {
			seen.disconnect();
			set(false);
		};
	}, []);

	return (
		<HomeLayout {...baseOptions(download.href)}>
		<div className="ml" ref={root}>
			<div>
				<Hero download={download} />
				<div className="ml-tone">
					<Videos />
				</div>
				<Library />
				<div className="ml-tone">
					<Sessions />
				</div>
				<Themes />
				<Steps download={download} />
				<Faq />
			</div>
			<Footer />
			<QueueBar download={download} />
		</div>
		</HomeLayout>
	);
}

/** One button for the visitor's own system, a quiet line of the rest. */
function DownloadButton({ download, id, hero }: { download: DownloadState; id?: string; hero?: boolean }) {
	const linux = download.visitor?.os === 'linux';
	return (
		<div className="ml-dl" id={id} data-h={hero ? 2 : undefined}>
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
								<a href={file.url}>{`${osLabel[file.os]} ${file.arch} ${kindLabel[file.kind].toLowerCase()}`}{file.size > 0 && ` (${megabytes(file.size)})`}</a>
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

/** The window, then the themes to wear it in. Maple dark shows without script. */
function Showcase() {
	const [id, setId] = useState<ThemeId>('maple-dark');
	const theme = THEMES.find((entry) => entry.id === id) ?? THEMES[0];
	return (
		<div data-h="3">
			<div className="ml-stage">
				<AppWindow colors={theme.colors} name={theme.name} />
				{THEMES.map((entry) => {
					const src = SHOTS[entry.id];
					return src ? (
						<img
							key={entry.id}
							className="ml-shot"
							data-on={entry.id === id}
							src={src}
							width={SHOT_SIZE.width}
							height={SHOT_SIZE.height}
							alt={entry.id === id ? `The Maple window in the ${entry.name} theme, listing songs from YouTube Music and from local files.` : ''}
							decoding="async"
						/>
					) : null;
				})}
			</div>
			<div className="ml-chips" role="group" aria-label="Theme of the window above">
				{THEMES.map((entry) => (
					<button
						key={entry.id}
						type="button"
						className="ml-chip"
						aria-pressed={entry.id === id}
						style={{ '--sw': entry.colors.primary } as CSSProperties}
						onClick={() => setId(entry.id)}
					>
						<i />
						{entry.name}
					</button>
				))}
			</div>
		</div>
	);
}

function Hero({ download }: { download: DownloadState }) {
	return (
		<section className="ml-w ml-hero" aria-labelledby="top">
			<h1 id="top" data-h="0">
				YouTube Music and your files, together.
			</h1>
			<p className="ml-lead" data-h="1">
				A free desktop player for Windows, macOS and Linux, written in Rust, with no browser inside.
			</p>
			<DownloadButton download={download} id="download" hero />
			<Showcase />
		</section>
	);
}

/** The landing's sections as the tracks of a queue, by the id of each heading. */
const TRACKS = [
	['top', 'YouTube Music and your files, together'],
	['videos', 'Switch a song to its video'],
	['library', 'One list for files and YouTube Music'],
	['sessions', 'Listen together, in step'],
	['themes', 'Themes are plain JSON files'],
	['install', 'Three steps to a first song'],
	['faq', 'Questions']
] as const;
/** The page as one 4:05 track; the seek bar walks through it as you scroll. */
const LENGTH = 245;
const ADVANCE = 7000;
const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;

/** Maple's player bar, docked at the foot of the landing. The page is the queue: the bar names the section
 *  you are in, previous and next jump between sections, play walks through them on its own until you
 *  scroll, and the seek bar is your place in the page (click it to jump). */
function QueueBar({ download }: { download: DownloadState }) {
	const [at, setAt] = useState(0);
	const [playing, setPlaying] = useState(false);
	const elapsed = useRef<HTMLSpanElement>(null);
	const fill = useRef<HTMLElement>(null);

	useLayoutEffect(() => {
		let frame = 0;
		const tick = () => {
			frame = 0;
			const room = document.documentElement.scrollHeight - innerHeight;
			const share = room > 0 ? Math.min(1, scrollY / room) : 0;
			if (elapsed.current) elapsed.current.textContent = clock(LENGTH * share);
			if (fill.current) fill.current.style.transform = `scaleX(${share})`;
			let current = 0;
			TRACKS.forEach(([id], index) => {
				const heading = document.getElementById(id);
				const top = heading?.closest('section')?.getBoundingClientRect().top ?? Infinity;
				if (top <= innerHeight * 0.45) current = index;
			});
			if (share > 0.995) current = TRACKS.length - 1;
			setAt(current);
		};
		const onScroll = () => {
			if (!frame) frame = requestAnimationFrame(tick);
		};
		tick();
		addEventListener('scroll', onScroll, { passive: true });
		addEventListener('resize', onScroll);
		return () => {
			removeEventListener('scroll', onScroll);
			removeEventListener('resize', onScroll);
			cancelAnimationFrame(frame);
		};
	}, []);

	const go = (index: number) => {
		const target = Math.max(0, Math.min(TRACKS.length - 1, index));
		const section = document.getElementById(TRACKS[target][0])?.closest('section');
		const smooth = !matchMedia('(prefers-reduced-motion: reduce)').matches;
		if (target === 0) scrollTo({ top: 0, behavior: smooth ? 'smooth' : 'auto' });
		else section?.scrollIntoView({ behavior: smooth ? 'smooth' : 'auto', block: 'start' });
	};

	// Play walks the queue; any scroll of your own, or the end of the page, stops it.
	useEffect(() => {
		if (!playing) return;
		const stop = () => setPlaying(false);
		const timer = setInterval(() => {
			if (at >= TRACKS.length - 1) return stop();
			go(at + 1);
		}, ADVANCE);
		addEventListener('wheel', stop, { passive: true });
		addEventListener('touchstart', stop, { passive: true });
		addEventListener('keydown', stop);
		return () => {
			clearInterval(timer);
			removeEventListener('wheel', stop);
			removeEventListener('touchstart', stop);
			removeEventListener('keydown', stop);
		};
	}, [playing, at]);

	const seek = (event: React.PointerEvent<HTMLDivElement>) => {
		const box = event.currentTarget.getBoundingClientRect();
		const share = Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
		setPlaying(false);
		scrollTo({ top: share * (document.documentElement.scrollHeight - innerHeight), behavior: 'auto' });
	};

	return (
		<div className="ml-queue" role="region" aria-label="Page player" data-ui>
			<div className="q-now">
				<span className="q-art">
					<img src="/maple-mark.svg" alt="" width={28} height={28} />
				</span>
				<span className="q-tt">
					<b aria-live="polite">{TRACKS[at][1]}</b>
					<span>
						Maple · {at + 1} of {TRACKS.length}
					</span>
				</span>
			</div>
			<div className="q-mid">
				<div className="q-ctl">
					<button type="button" className="q-btn" aria-label="Previous section" disabled={at === 0} onClick={() => go(at - 1)}>
						<Icon name="back" />
					</button>
					<button type="button" className="q-btn q-pp" aria-label={playing ? 'Stop walking through the page' : 'Walk through the page'} aria-pressed={playing} onClick={() => setPlaying(!playing)}>
						<Icon name={playing ? 'pause' : 'play'} />
					</button>
					<button type="button" className="q-btn" aria-label="Next section" disabled={at === TRACKS.length - 1} onClick={() => go(at + 1)}>
						<Icon name="next" />
					</button>
				</div>
				<div className="q-seek" aria-hidden="true">
					<span ref={elapsed}>0:00</span>
					<div className="q-track" onPointerDown={seek}>
						<i ref={fill} />
					</div>
					<span>{clock(LENGTH)}</span>
				</div>
			</div>
			<div className="q-end">
				<a className="q-dl" href={download.href}>
					Download
				</a>
			</div>
		</div>
	);
}

function Reveal({ step = 0, children, className }: { step?: 0 | 1 | 2 | 3; children: ReactNode; className?: string }) {
	return (
		<div data-r={step} className={className}>
			{children}
		</div>
	);
}

function Videos() {
	return (
		<section className="ml-w ml-sec ml-videos ml-grid" aria-labelledby="videos" data-s>
			<Reveal step={2} className="pic">
				<VideoCrop />
			</Reveal>
			<div className="ml-copy">
				<Reveal step={0}>
					<h2 id="videos">Switch a song to its video.</h2>
				</Reveal>
				<Reveal step={1}>
					<p>Turn music videos on in Settings, then flip Song or Video above the cover. Maple remembers the choice for the next songs and after a restart.</p>
					<p className="ml-note" style={{ marginTop: '0.75rem' }}>Signed-in accounts, on Windows and macOS.</p>
				</Reveal>
				<Reveal step={3}>
					<a href="/docs/settings" className="ml-link">Playback settings</a>
				</Reveal>
			</div>
		</section>
	);
}

function Library() {
	return (
		<section className="ml-w ml-sec ml-library ml-grid" aria-labelledby="library" data-s>
			<Reveal step={0} className="head">
				<h2 id="library" style={{ maxWidth: '16ch' }}>One list for files and YouTube Music.</h2>
			</Reveal>
			<Reveal step={1} className="body">
				<p>
					Add your music folders and Maple scans them, subfolders included: MP3, FLAC, M4A, AAC, OGG, Opus, WAV and more. Songs from your account sit beside them, and the All, Songs and Videos chips narrow the list.
				</p>
				<p>Covers and lyrics come from the files and the folders next to them, so a local track looks like any other.</p>
			</Reveal>
			<Reveal step={2} className="pic">
				<LibraryCrop />
			</Reveal>
		</section>
	);
}

function Sessions() {
	return (
		<section className="ml-w ml-sec ml-sessions ml-grid" aria-labelledby="sessions" data-s>
			<div className="ml-copy">
				<Reveal step={0}>
					<h2 id="sessions">Listen together, in step.</h2>
				</Reveal>
				<Reveal step={1}>
					<p>Start a Session from the player bar and share the six-digit code. When anyone plays, pauses or seeks, it happens for everyone.</p>
					<p style={{ marginTop: '1.25rem' }}>Everyone signs in to YouTube Music, and local files are never shared. You can point Sessions at your own server instead of the official one.</p>
				</Reveal>
				<Reveal step={3}>
					<a href="/docs/sessions" className="ml-link">How Sessions work</a>
				</Reveal>
			</div>
			<Reveal step={2} className="pic">
				<SessionCrop />
			</Reveal>
		</section>
	);
}

/** The first keys of the bundled Nord file, as the themes folder holds it. */
const NORD = `{
  "name": "Nord",
  "author": "Arctic Ice Studio",
  "version": 1,
  "theme": {
    "background": "#2e3440",
    "foreground": "#d8dee9",
    "muted": "#434c5e",
    "secondary": "#3b4252",
    "primary": "#88c0d0",
    "primary_foreground": "#2e3440"
  }
}`;

function Themes() {
	return (
		<section className="ml-band ml-themes" aria-labelledby="themes" data-s>
			<div className="ml-w ml-grid">
				<Reveal step={0} className="head">
					<h2 id="themes" style={{ maxWidth: '16ch' }}>Themes are plain JSON files.</h2>
				</Reveal>
				<Reveal step={1} className="body">
					<p>Drop one in the themes folder and it applies as soon as you save. Browse what the community shared, and install it from inside Maple after a preview.</p>
					<Link to="/themes" className="ml-link">Browse the themes</Link>
				</Reveal>
				<Reveal step={2} className="file">
					<ScrollArea axis="horizontal" className="ml-code" viewportClassName="ml-code-vp" viewportProps={{ tabIndex: 0 }}>
						<pre><code>{NORD}</code></pre>
					</ScrollArea>
					<p className="ml-note">nord.json, six of its 30 colours.</p>
				</Reveal>
				<Reveal step={3} className="pic">
					<ThemeCrop />
				</Reveal>
			</div>
		</section>
	);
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
		<section className="ml-coral ml-steps" id="steps" aria-labelledby="install" data-s>
			<div className="ml-w">
				<Reveal step={0}>
					<h2 id="install">Three steps to a first song.</h2>
				</Reveal>
				<ol>
					<li>
						<Reveal step={1}>
							<p className="say">First, install it.</p>
						</Reveal>
						<Reveal step={2}>
							<DownloadButton download={download} />
						</Reveal>
						<Reveal step={3}>
							<p>On macOS, open the disk image, drag Maple to Applications, then clear the quarantine flag once.</p>
							<div className="code" style={{ marginTop: '1rem' }}>
								<pre style={{ margin: 0 }}><code>{QUARANTINE}</code></pre>
								<CopyButton text={QUARANTINE} />
							</div>
						</Reveal>
					</li>
					<li>
						<Reveal step={1}>
							<p className="say">Then, point it at your music.</p>
						</Reveal>
						<Reveal step={2}>
							<div className="path">
								<span>Settings, Account, Music folders</span>
								<b>D:\Music</b>
							</div>
						</Reveal>
						<Reveal step={3}>
							<FilesCrop />
						</Reveal>
					</li>
					<li>
						<Reveal step={1}>
							<p className="say">Finally, make it yours.</p>
						</Reveal>
						<Reveal step={2}>
							<div className="path">
								<b>Catppuccin Mocha</b>
								<span>Settings, Appearance, Theme</span>
							</div>
						</Reveal>
						<Reveal step={3}>
							<ul className="ml-swatches">
								{THEMES.map((theme) => (
									<li key={theme.id} style={{ '--sw': theme.colors.primary } as CSSProperties}>
										<i />
										{theme.name}
									</li>
								))}
							</ul>
						</Reveal>
					</li>
				</ol>
			</div>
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
		<section className="ml-w ml-sec ml-faq ml-grid" aria-labelledby="faq" data-s>
			<Reveal step={0} className="head">
				<h2 id="faq">Questions</h2>
				<p style={{ marginTop: '1.25rem' }}>
					<Link to="/faq" className="ml-link">More answers in the FAQ</Link>
				</p>
			</Reveal>
			<div className="list">
				{answers.map(([question, answer], index) => (
					<Reveal key={question} step={(Math.min(index, 3) + 0) as 0 | 1 | 2 | 3}>
						<h3>{question}</h3>
						<p>{answer}</p>
					</Reveal>
				))}
			</div>
		</section>
	);
}

function Footer() {
	return (
		<footer className="ml-w ml-foot">
			<div className="ml-grid cols">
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
			</div>
			{/* The mark at cap height (Inter caps are 0.727em, 218 at 300) beside the wordmark, together the full width. */}
			<svg className="ml-word" viewBox="0 0 1000 310" role="img" aria-label="Maple">
				<image href="/maple-mark.svg" x="0" y="30" width="220" height="220" />
				<text x="238" y="250" fontSize="300" textLength="762" lengthAdjust="spacingAndGlyphs">Maple</text>
			</svg>
			<p className="legal">Maple is an unofficial client and is not affiliated with, endorsed by or sponsored by Google or YouTube.</p>
		</footer>
	);
}
