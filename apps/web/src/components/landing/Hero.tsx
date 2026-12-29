import { HomeWindow } from '@/components/app-mock/AppWindow';
import { Beat } from '@/components/landing/Beat';
import { DownloadButton } from '@/components/landing/Download';
import type { DownloadState } from '@/lib/releases-hook';

/** The first screen: the words, and the window running off the page's edge until the scroll pulls it in. */
export function Hero({ download }: { download: DownloadState }) {
	return (
		<Beat
			id="hero"
			len={0.6}
			side="off"
			focus={[0, 0, 800, 768]}
			phone={[195, 36, 480, 650]}
			ground="amber"
			label="Maple's home screen: pinned playlists, a greeting, quick picks, shelves from your library and the player bar."
			say={
				<>
					<h1 className="mw-title">
						All your music <br />
						in one window.
					</h1>
					<p className="mw-lede">A free desktop player for YouTube Music and your own files.</p>
					<div className="mw-get">
						<DownloadButton download={download} />
						<a className="btn-quiet btn-lg" href="#download">
							{download.visitor?.os && download.visitor.os !== 'windows' ? 'Other systems' : 'macOS and Linux'}
						</a>
					</div>
				</>
			}
			window={<HomeWindow />}
		/>
	);
}
