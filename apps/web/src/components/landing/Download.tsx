import { kindLabel, megabytes, osLabel, type Kind, type Os } from '@/lib/releases';
import type { DownloadState } from '@/lib/releases-hook';

const files: [Os, Kind, string][] = [
	['windows', 'installer', 'Installer, x64'],
	['macos', 'dmg', 'Disk image, Apple silicon'],
	['linux', 'appimage', 'AppImage, x64'],
	['windows', 'portable', 'No install, x64']
];

export function DownloadButton({ download }: { download: DownloadState }) {
	return (
		<a className="btn btn-lg" href={download.href}>
			{download.label}
			{download.size > 0 && <small>{megabytes(download.size)}</small>}
			<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
				<path d="M12 4v13M6 12l6 6 6-6" />
			</svg>
		</a>
	);
}

/** The closing download section: the visitor's own file as the button, the others beside it. */
export function Download({ download }: { download: DownloadState }) {
	return (
		<section className="mw-plain mw-download" id="download" aria-labelledby="download-title" data-ground="#0a0a0a">
			<div>
				<h2 id="download-title">Get Maple.</h2>
				<p className="mw-lede">Free, for Windows, macOS and Linux.</p>
				<DownloadButton download={download} />
				<p>
					<a href={download.page}>{download.version ? `Version ${download.version}, all releases` : 'All releases'}</a>
				</p>
			</div>
			<ul>
				{files.map(([os, kind, about]) => {
					const file = download.others.find((other) => other.os === os && other.kind === kind);
					// known files without this one: it is the button's own, or the release does not have it
					if (!file && download.others.length > 0) return null;
					return (
						<li key={os + kind}>
							<a className="mw-file" href={file?.url ?? `${download.page}/latest`}>
								<b>{kind === 'portable' ? `${osLabel[os]}, ${kindLabel[kind].toLowerCase()}` : osLabel[os]}</b>
								<span>{about}</span>
								{file && file.size > 0 && <small>{megabytes(file.size)}</small>}
							</a>
						</li>
					);
				})}
			</ul>
		</section>
	);
}
