import { useEffect, useState } from 'react';
import { detect, fetchLatest, kindLabel, megabytes, osLabel, pick, RELEASES_PAGE, type Download, type Latest, type Visitor } from './releases';

export type DownloadState = {
	href: string;
	label: string;
	detail: string | null;
	others: Download[];
	version: string | null;
	visitor: Visitor | null;
	page: string;
};

// What the server renders and what the visitor gets when GitHub says no: a plain link.
const fallback: DownloadState = {
	href: `${RELEASES_PAGE}/latest`,
	label: 'Download Maple',
	detail: null,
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

export function useDownload(): DownloadState {
	const [state, setState] = useState(fallback);
	useEffect(() => {
		const abort = new AbortController();
		Promise.all([detectVisitor(), fetchLatest(abort.signal)]).then(([visitor, latest]) => {
			if (abort.signal.aborted || !latest) return;
			setState(build(visitor, latest));
		});
		return () => abort.abort();
	}, []);
	return state;
}

function build(visitor: Visitor, latest: Latest): DownloadState {
	const file = pick(latest.downloads, visitor);
	const others = latest.downloads.filter((entry) => entry !== file);
	if (!file || !visitor.os) return { ...fallback, others, version: latest.version, visitor, page: latest.page };
	return {
		href: file.url,
		label: `Download for ${osLabel[visitor.os]}`,
		detail: `${file.arch} · ${latest.version} · ${kindLabel[file.kind]} · ${megabytes(file.size)}`,
		others,
		version: latest.version,
		visitor,
		page: latest.page
	};
}
