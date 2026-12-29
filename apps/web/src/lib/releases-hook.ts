import { useEffect, useState } from 'react';
import { detect, fetchLatest, osLabel, pick, RELEASES_PAGE, type Download, type Latest, type Visitor } from './releases';

export type DownloadState = {
	href: string;
	label: string;
	/** Bytes of the visitor's own file, 0 while unknown. */
	size: number;
	others: Download[];
	version: string | null;
	visitor: Visitor | null;
	page: string;
};

// What the server renders and what the visitor gets when GitHub says no: a plain link.
export const fallback: DownloadState = {
	href: `${RELEASES_PAGE}/latest`,
	label: 'Download Maple',
	size: 0,
	others: [],
	version: null,
	visitor: null,
	page: RELEASES_PAGE
};

async function detectVisitor(): Promise<Visitor> {
	const data = (navigator as Navigator & {
		userAgentData?: { platform: string; getHighEntropyValues(keys: string[]): Promise<Record<string, string>> };
	}).userAgentData;
	const hints = await data?.getHighEntropyValues(['architecture', 'bitness', 'platform']).catch(() => undefined);
	return detect(navigator.userAgent, hints ?? (data ? { platform: data.platform } : {}));
}

/** Starts from what the server chose for this visitor, so the first paint already shows the final button.
 *  The browser's own hints (a Mac's or a Windows PC's CPU) may still pick another file afterwards. */
export function useDownload(initial: DownloadState = fallback): DownloadState {
	const [state, setState] = useState(initial);
	useEffect(() => {
		const abort = new AbortController();
		Promise.all([detectVisitor(), fetchLatest(abort.signal)]).then(([visitor, latest]) => {
			if (abort.signal.aborted || !latest) return;
			const next = build(visitor, latest);
			setState(next);
		});
		return () => abort.abort();
	}, []);
	return state;
}

/** The files every release ships, before GitHub says their sizes, so the first paint has the final shape. */
const planned: Latest = {
	version: '',
	page: RELEASES_PAGE,
	downloads: (
		[
			['windows', 'x64', 'installer'],
			['windows', 'x64', 'portable'],
			['macos', 'arm64', 'dmg'],
			['linux', 'x64', 'appimage']
		] as const
	).map(([os, arch, kind]) => ({ os, arch, kind, size: 0, name: `${os}-${kind}`, url: `${RELEASES_PAGE}/latest` }))
};

/** The button for a visitor whose system is known but whose release data has not arrived (the server's render). */
export function planFor(visitor: Visitor): DownloadState {
	return build(visitor, planned);
}

export function build(visitor: Visitor, latest: Latest): DownloadState {
	const file = pick(latest.downloads, visitor);
	const others = latest.downloads.filter((entry) => entry !== file);
	if (!file || !visitor.os) return { ...fallback, others, version: latest.version || null, visitor, page: latest.page };
	return {
		href: file.url,
		label: `Download for ${osLabel[visitor.os]}`,
		size: file.size,
		others,
		version: latest.version || null,
		visitor,
		page: latest.page
	};
}
