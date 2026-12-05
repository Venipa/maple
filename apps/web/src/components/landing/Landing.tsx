import '@/components/landing/landing.css';
import { AppWindow } from '@/components/app-mock/AppWindow';
import { FilesCrop, LibraryCrop, SessionCrop, ThemeCrop, VideoCrop } from '@/components/app-mock/Crops';
import { THEMES, type ThemeId } from '@/components/app-mock/palettes';
import { SHOT_SIZE, SHOTS } from '@/components/landing/shots';
import { useDownload, type DownloadState } from '@/lib/releases-hook';
import { osLabel, kindLabel, megabytes } from '@/lib/releases';
import { baseOptions } from '@/lib/layout.shared';
import { Link } from '@tanstack/react-router';
import { HomeLayout } from 'fumadocs-ui/layouts/home';
import { useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';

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
				<Videos />
				<Library />
				<Sessions />
				<Themes />
				<Steps download={download} />
				<Faq />
			</div>
			<Footer />
		</div>
		</HomeLayout>
	);
}

/** One button for the visitor's own system, a quiet line of the rest. */
function DownloadButton({ download, id, hero }: { download: DownloadState; id?: string; hero?: boolean }) {
	const linux = download.visitor?.os === 'linux';
	return (
		<div className="ml-dl" id={id} data-h={hero ? 2 : undefined}>
			<a className={hero ? 'ml-btn ml-play' : 'ml-btn'} href={download.href}>
				{hero && <span className="ml-play-ico" aria-hidden="true" />}
				<span className="ml-btn-text">
					<span>{download.label}</span>
					{download.detail && <small>{download.detail}</small>}
				</span>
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
			<div className="ml-np">
				<div className="ml-cover" data-h="0" aria-hidden="true">
					<img src="/maple-mark.svg" alt="" width={120} height={120} />
				</div>
				<div className="ml-np-text">
					<h1 id="top" data-h="0">
						YouTube Music and your files, together.
					</h1>
					<p className="ml-lead" data-h="1">
						A free desktop player for Windows, macOS and Linux, written in Rust, with no browser inside.
					</p>
				</div>
			</div>
			<Seek />
			<DownloadButton download={download} id="download" hero />
			<Showcase />
		</section>
	);
}

/** Length of the hero's "track"; the seek bar walks through it as the page scrolls. */
const TRACK = 245;
const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;

/** The player's seek bar across the hero. The fill and the handle follow the page's scroll through CSS
 *  (a scroll timeline, off the main thread); the script only keeps the elapsed time in step. Without either
 *  it simply rests at 1:48. */
function Seek() {
	const elapsed = useRef<HTMLSpanElement>(null);
	useLayoutEffect(() => {
		let frame = 0;
		const tick = () => {
			frame = 0;
			const room = document.documentElement.scrollHeight - innerHeight;
			const at = room > 0 ? scrollY / room : 0;
			if (elapsed.current) elapsed.current.textContent = clock(TRACK * (0.06 + 0.94 * at));
		};
		const onScroll = () => {
			if (!frame) frame = requestAnimationFrame(tick);
		};
		if (CSS.supports('animation-timeline: scroll()')) {
			tick();
			addEventListener('scroll', onScroll, { passive: true });
		}
		return () => {
			removeEventListener('scroll', onScroll);
			cancelAnimationFrame(frame);
		};
	}, []);
	return (
		<div className="ml-seek-row" data-h="1" aria-hidden="true">
			<span ref={elapsed}>1:48</span>
			<div className="ml-seek">
				<i />
				<div className="ml-seek-rail">
					<b />
				</div>
			</div>
			<span>{clock(TRACK)}</span>
		</div>
	);
}
/** One part of a section; step 0 to 3 sets the stagger (0, 60, 130 and 210 ms). */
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
					<div className="ml-code">
						<pre><code>{NORD}</code></pre>
					</div>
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
