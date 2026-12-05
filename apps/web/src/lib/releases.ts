export const REPO = 'Venipa/maple';
export const RELEASES_PAGE = `https://github.com/${REPO}/releases`;

export type Os = 'windows' | 'macos' | 'linux';
export type Arch = 'x64' | 'arm64';
export type Kind = 'installer' | 'portable' | 'dmg';

export type Download = { os: Os; arch: Arch; kind: Kind; size: number; name: string; url: string };
export type Latest = { version: string; page: string; downloads: Download[] };

type GithubAsset = { name: string; size: number; browser_download_url: string };
type GithubRelease = { tag_name: string; html_url: string; assets: GithubAsset[] };

/** Maps the files `release.yml` uploads; checksums and anything unknown are left out. */
export function mapAsset(asset: GithubAsset): Download | null {
	const name = asset.name.toLowerCase();
	if (name.startsWith('sha256sums')) return null;
	let os: Os;
	let kind: Kind;
	if (name.endsWith('.dmg')) [os, kind] = ['macos', 'dmg'];
	else if (name.endsWith('.exe')) [os, kind] = ['windows', name.includes('setup') ? 'installer' : 'portable'];
	else return null;
	// The Windows installer's name carries no CPU; it is built for x64.
	const arch: Arch = /arm64|aarch64/.test(name) ? 'arm64' : 'x64';
	return { os, arch, kind, size: asset.size, name: asset.name, url: asset.browser_download_url };
}

export function mapRelease(release: GithubRelease): Latest {
	return {
		version: release.tag_name.replace(/^v/, ''),
		page: release.html_url,
		downloads: release.assets.map(mapAsset).filter((entry): entry is Download => entry !== null)
	};
}

export type Visitor = { os: Os | null; arch: Arch };

type Hints = { platform?: string; architecture?: string; bitness?: string };

/** The high-entropy hints win over the user agent; a Mac is taken as Apple silicon unless told otherwise. */
export function detect(ua: string, hints: Hints = {}): Visitor {
	const text = `${hints.platform ?? ''} ${ua}`.toLowerCase();
	let os: Os | null = null;
	if (/windows|win32|win64/.test(text)) os = 'windows';
	else if (/mac|iphone|ipad/.test(text)) os = 'macos';
	else if (/linux|x11|cros/.test(text) && !/android/.test(text)) os = 'linux';
	const cpu = (hints.architecture ?? '').toLowerCase();
	let arch: Arch = os === 'macos' ? 'arm64' : 'x64';
	if (cpu === 'arm') arch = 'arm64';
	else if (cpu === 'x86' && os) arch = 'x64';
	else if (!cpu && /arm64|aarch64/.test(ua.toLowerCase())) arch = 'arm64';
	return { os, arch };
}

/** The best file for the visitor, or null when none fits (then the button links to the releases page). */
export function pick(downloads: Download[], visitor: Visitor): Download | null {
	if (!visitor.os) return null;
	const mine = downloads.filter((entry) => entry.os === visitor.os);
	const rank = (entry: Download) => (entry.arch === visitor.arch ? 0 : 2) + (entry.kind === 'portable' ? 1 : 0);
	const best = [...mine].sort((a, b) => rank(a) - rank(b))[0];
	if (!best) return null;
	// Windows on ARM runs the x64 build; a Mac on Intel cannot run an arm64 one.
	if (best.arch !== visitor.arch && !(visitor.os === 'windows' && visitor.arch === 'arm64')) return null;
	return best;
}

export const osLabel: Record<Os, string> = { windows: 'Windows', macos: 'macOS', linux: 'Linux' };
export const kindLabel: Record<Kind, string> = { installer: 'Installer', portable: 'Portable', dmg: 'Disk image' };

export function megabytes(size: number): string {
	return `${Math.round(size / 1_000_000)} MB`;
}

/** Dev goes through the cached `/__github` route of vite.config.ts; production asks GitHub directly. */
export async function fetchLatest(signal?: AbortSignal): Promise<Latest | null> {
	const base = import.meta.env.DEV ? '/__github' : 'https://api.github.com';
	try {
		const response = await fetch(`${base}/repos/${REPO}/releases/latest`, {
			signal,
			headers: { Accept: 'application/vnd.github+json' }
		});
		if (!response.ok) return null; // includes the 403 and 429 of a rate limit
		return mapRelease((await response.json()) as GithubRelease);
	} catch {
		return null;
	}
}
