import { expect, test } from 'bun:test';
import { detect, mapRelease, pick } from './releases';

const asset = (name: string, size = 24_000_000) => ({ name, size, browser_download_url: `https://x/${name}` });
const latest = mapRelease({
	tag_name: 'v1.1.0',
	html_url: 'https://github.com/Venipa/maple/releases/tag/v1.1.0',
	assets: [
		asset('Maple-Setup.exe'),
		asset('maple-v1.1.0-windows-x64.exe'),
		asset('maple-v1.1.0-macos-arm64.dmg', 30_000_000),
		asset('SHA256SUMS'),
		asset('SHA256SUMS.sig', 64)
	]
});

test('maps the files release.yml uploads and drops the checksums', () => {
	expect(latest.version).toBe('1.1.0');
	expect(latest.downloads.map((d) => [d.os, d.arch, d.kind])).toEqual([
		['windows', 'x64', 'installer'],
		['windows', 'x64', 'portable'],
		['macos', 'arm64', 'dmg']
	]);
});

test('windows x64 gets the installer, not the portable build', () => {
	const chosen = pick(latest.downloads, detect('Mozilla/5.0 (Windows NT 10.0; Win64; x64)', { platform: 'Windows', architecture: 'x86' }));
	expect(chosen?.name).toBe('Maple-Setup.exe');
});

test('windows on ARM falls back to the x64 build', () => {
	const visitor = detect('Mozilla/5.0 (Windows NT 10.0)', { platform: 'Windows', architecture: 'arm' });
	expect(visitor.arch).toBe('arm64');
	expect(pick(latest.downloads, visitor)?.name).toBe('Maple-Setup.exe');
});

test('a Mac is arm64 by default and Intel gets nothing', () => {
	const mac = detect('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)');
	expect(pick(latest.downloads, mac)?.kind).toBe('dmg');
	expect(pick(latest.downloads, detect('Mac', { platform: 'macOS', architecture: 'x86' }))).toBeNull();
});

test('linux and unknown systems get no file', () => {
	expect(pick(latest.downloads, detect('Mozilla/5.0 (X11; Linux x86_64)'))).toBeNull();
	expect(pick(latest.downloads, detect('curl'))).toBeNull();
});
