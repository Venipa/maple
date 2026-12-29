import { Home, HomeWindow, PlayerBar, Scaled } from '@/components/app-mock/AppWindow';
import { rows } from '@/components/app-mock/data';
import { Icon } from '@/components/app-mock/icons';
import { paletteVars, THEMES } from '@/components/app-mock/palettes';
import { CodeDialog, EditDialog, EqualizerScreen, LibraryScreen, Members, MergeDialog, MergeMenu, PlayerScreen, PlaylistScreen, QueuePanel, Toast, Window } from '@/components/app-mock/Screens';
import { Beat } from '@/components/landing/Beat';
import { Link } from '@tanstack/react-router';
import type { CSSProperties } from 'react';

/** The bundled themes the window puts on as you scroll, one over the other. */
const skins = ['nord', 'gruvbox', 'rose-pine', 'catppuccin'].map((id) => THEMES.find((theme) => theme.id === id)!);

/** Both ends of a transport state, stacked; the Session pauses for everyone. */
const transport = (
	<>
		<Icon name="pause" className="p-pause" />
		<Icon name="play" className="p-play" />
	</>
);
const clock = (
	<span className="stack">
		<span className="was">1:48 / 4:05</span>
		<span className="is">2:54 / 4:05</span>
	</span>
);

/** Every beat after the first, in order. */
export function Scenes() {
	return (
		<>
			<Beat
				id="library"
				len={0.9}
				side="start"
				focus={[195, 0, 897, 692]}
				tight
				phone={[207, 36, 500, 640]}
				ground="blue"
				label="The Maple Library page: one table that lists songs from files on this computer and from YouTube Music together."
				say={
					<>
						<h2 className="heading">Files and YouTube, one list.</h2>
						<p>Add your music folders and they sit beside your YouTube Music library, searched together.</p>
						<p className="mw-formats">MP3, FLAC, M4A, AAC, OGG, Opus, WAV</p>
					</>
				}
				window={
					<Window on="Library" panel={<QueuePanel />}>
						<LibraryScreen />
					</Window>
				}
			/>
			<Beat
				id="player"
				len={0.8}
				side="over"
				focus={[0, 0, 1422, 768]}
				phone={[276, 40, 470, 600]}
				ground="amber"
				label="The open player: the Song and Video switch over a large cover of two paper boats, and the queue beside it."
				say={
					<>
						<h2 className="heading">Press play on any of them.</h2>
						<div className="mw-text">
							<p>The player opens out of the bar, with the queue beside the cover. A file and a stream play the same way.</p>
						</div>
					</>
				}
				window={
					<Window on="Library">
						<PlayerScreen side="queue" />
					</Window>
				}
			/>
			<Beat
				id="lyrics"
				len={1.2}
				side="start"
				focus={[790, 40, 632, 652]}
				phone={[800, 40, 500, 652]}
				tight
				ground="amber"
				label="The lyrics beside the player, the line being sung lit word by word."
				say={
					<>
						<h2 className="heading">Lyrics in time with the song.</h2>
						<p>Synced lyrics from several sources, or from your own .lrc and .ttml files.</p>
						<p>Word by word where the source has the timing, line by line otherwise.</p>
					</>
				}
				window={
					<Window on="Library">
						<PlayerScreen side="lyrics" />
					</Window>
				}
			/>
			<Beat
				id="video"
				len={0.9}
				side="end"
				focus={[222, 36, 560, 656]}
				phone={[236, 40, 532, 620]}
				tight
				ground="ember"
				label="The switch above the cover set to Video, with the music video playing where the cover was."
				say={
					<>
						<h2 className="heading">Switch a song to its video.</h2>
						<p>One switch above the cover.</p>
						<p className="mw-quiet">Signed-in accounts, on Windows and macOS.</p>
						<p>
							<a href="/docs/settings">Playback settings</a>
						</p>
					</>
				}
				window={
					<Window on="Library">
						<PlayerScreen side="queue" video />
					</Window>
				}
			/>
			<Beat
				id="code"
				len={0.8}
				side="start"
				focus={[361, 76, 700, 580]}
				phone={[481, 100, 460, 540]}
				ground="green"
				label="The Maple dialog that shows a six-digit Session code."
				say={
					<>
						<h2 className="heading">Listen together, in step.</h2>
						<p>Start a Session and share the six-digit code.</p>
						<p>Everyone signs in to YouTube Music. Local files are never shared.</p>
						<p>
							<a href="/docs/sessions">How Sessions work</a>
						</p>
					</>
				}
				window={
					<Window on="Library" over={<CodeDialog />}>
						<PlayerScreen side="queue" video />
					</Window>
				}
			/>
			<Beat
				id="step"
				len={0.9}
				side="start"
				focus={[195, 36, 1227, 732]}
				phone={[1150, 36, 272, 360]}
				ground="green"
				label="The Members panel lists You, Mika and Noor beside the player; a second player bar from another computer stands at the same place in the song."
				say={
					<>
						<h3 className="heading">Play, pause and seek happen for everyone.</h3>
						<p>Whoever joined hears the same moment of the same song.</p>
					</>
				}
				window={
					<Window on="Library" panel={<Members />} play={transport} clock={clock} over={<Toast className="wide joined-toast">Noor joined the Session</Toast>}>
						<PlayerScreen side="queue" video />
					</Window>
				}
			>
				<div className="mw-friend">
					<p>Noor's Maple, on another computer</p>
					<Scaled width={640}>
						<PlayerBar now={rows[1]} play={transport} clock={clock} />
					</Scaled>
				</div>
			</Beat>
			<Beat
				id="themes"
				len={1}
				side="over"
				focus={[0, 0, 1422, 768]}
				phone={[195, 36, 480, 650]}
				ground="neutral"
				label="Maple's home screen in the colours of four bundled themes: Nord, Gruvbox, Rosé Pine and Catppuccin Mocha."
				say={
					<>
						<div className="mw-text">
							<h2 className="heading">Make it yours.</h2>
							<div className="mw-files" aria-hidden="true">
								{skins.map((theme) => (
									<code key={theme.id}>
										<b>{theme.file}</b>
										<span>"background": "{theme.colors.background}",</span>
										<span>"primary": "{theme.colors.primary}"</span>
									</code>
								))}
							</div>
						</div>
						<div className="mw-text">
							<p>A theme is one JSON file; it applies as you save. Community themes install from inside Maple after a preview.</p>
							<p>
								<Link to="/themes">Browse the themes</Link>
							</p>
						</div>
					</>
				}
				window={
					<Window
						on="Home"
						over={skins.map((theme, at) => (
							<div key={theme.id} className={`mw-skin o${at}`} style={paletteVars(theme.colors) as CSSProperties}>
								<HomeWindow />
							</div>
						))}
					>
						<Home />
					</Window>
				}
			/>
			<Beat
				id="mix"
				len={1.1}
				side="start"
				focus={[195, 0, 897, 692]}
				tight
				phone={[207, 36, 470, 620]}
				ground="rose"
				label="The playlist Road trip holding songs from YouTube Music and files from this computer in one list."
				say={
					<>
						<h2 className="heading">One playlist for all of it.</h2>
						<p>New in 1.6: songs from YouTube and files from your PC in the same playlist, in your order.</p>
						<p className="mw-quiet">A note marks your files.</p>
					</>
				}
				window={
					<Window panel={<QueuePanel />}>
						<PlaylistScreen mark="file" />
					</Window>
				}
			/>
			<Beat
				id="keep"
				len={1.1}
				side="end"
				focus={[195, 0, 897, 692]}
				tight
				phone={[213, 60, 460, 620]}
				ground="rose"
				label="Road trip is now a playlist on YouTube Music, and its files carry a cloud mark: they are uploaded."
				say={
					<>
						<h3 className="heading">Keep it where you like.</h3>
						<p>A playlist lives on YouTube Music or only in Maple, and moves between the two with its songs, order and cover.</p>
						<p>Upload your files and your phone plays them too.</p>
					</>
				}
				window={
					<Window
						panel={<QueuePanel />}
						over={
							<>
								<EditDialog />
								<Toast className="sending">Uploading 3 files</Toast>
								<Toast className="done">“Road trip” is on YouTube Music now</Toast>
							</>
						}
					>
						<PlaylistScreen mark="upload" online="switching" />
					</Window>
				}
			/>
			<Beat
				id="merge"
				len={1}
				side="start"
				focus={[0, 0, 897, 692]}
				tight
				phone={[0, 36, 470, 640]}
				ground="rose"
				label="Merging the playlist Night drive into Road trip: three songs are added, one is already there, and Night drive is deleted afterwards."
				say={
					<>
						<h3 className="heading">Two playlists into one.</h3>
						<p>“Merge with playlist…” puts one playlist into another. Here, Night drive goes into Road trip.</p>
					</>
				}
				window={
					<Window
						panel={<QueuePanel />}
						over={
							<>
								<MergeMenu />
								<MergeDialog />
							</>
						}
					>
						<PlaylistScreen mark="cloud" online />
					</Window>
				}
			/>
			<Beat
				id="merged"
				len={1}
				side="end"
				focus={[0, 0, 897, 692]}
				tight
				phone={[0, 36, 470, 660]}
				ground="rose"
				label="Road trip now holds nine songs, and Night drive is gone from the pinned playlists."
				say={
					<>
						<h3 className="heading">Gone only when everything arrived.</h3>
						<p>The old playlist is deleted only once every song is in the other one.</p>
					</>
				}
				window={
					<Window panel={<QueuePanel />} over={<Toast className="done">Merged into “Road trip”</Toast>}>
						<PlaylistScreen mark="cloud" online merged />
					</Window>
				}
			/>
			<Beat
				id="native"
				len={0.9}
				side="start"
				focus={[195, 0, 897, 692]}
				tight
				phone={[207, 36, 470, 640]}
				ground="black"
				label="Maple's Equalizer page with the Bass boost sound, its response curve and the bass and treble sliders."
				say={
					<>
						<h2 className="heading">A real app, not a browser tab.</h2>
						<p>Written in Rust, no Electron.</p>
						<p>Media keys, tray, equalizer, Discord status and scrobbling.</p>
					</>
				}
				window={
					<Window panel={<QueuePanel />}>
						<EqualizerScreen />
					</Window>
				}
			/>
		</>
	);
}
