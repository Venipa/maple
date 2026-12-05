import { repo } from '$lib/data/links';

const releases = `${repo}/releases/latest`;

export type Step = { caption: string; command: string; link?: string; hint?: string };

const source: Step = {
	caption: 'Or build it from source',
	command: `git clone ${repo}\ncd maple\nbun install\nbun run build`,
	hint: 'Needs the Rust toolchain from apps/desktop/rust-toolchain.toml and Bun. The binary lands in apps/desktop/target/release.'
};

export const platforms: {
	id: string;
	mark: string;
	label: string;
	prompt: string;
	steps: Step[];
	note: string;
}[] = [
	{
		id: 'windows',
		mark: 'windows',
		label: 'Windows',
		prompt: '>',
		steps: [
			{
				caption: 'Download the latest release and run the installer',
				link: releases,
				command: 'releases/latest'
			},
			source
		],
		note: 'Installers and portable builds are attached to each release when one is published.'
	},
	{
		id: 'macos',
		mark: 'apple',
		label: 'macOS',
		prompt: '$',
		steps: [
			{
				caption: 'Download the latest disk image',
				link: releases,
				command: 'releases/latest'
			},
			{
				caption: 'Clear the quarantine flag',
				command: 'xattr -dr com.apple.quarantine /Applications/Maple.app',
				hint: 'The app is not signed yet, so macOS quarantines it on the first install.'
			},
			source
		],
		note: 'The app is not signed with an Apple developer certificate yet. Clear the quarantine flag after installing, and again if macOS blocks it after an update.'
	},
	{
		id: 'linux',
		mark: 'linux',
		label: 'Linux',
		prompt: '$',
		steps: [
			{
				caption: 'Download the AppImage from the latest release',
				link: releases,
				command: 'releases/latest'
			},
			{
				caption: 'Make it executable and run it',
				command: 'chmod +x maple-*.AppImage\n./maple-*.AppImage'
			},
			source
		],
		note: 'Install the ALSA plugin for your sound server if there is no sound: pipewire-alsa on PipeWire, pulseaudio-alsa on PulseAudio.'
	}
];

/** Picks the install tab for the visitor's OS, falling back to Windows. */
export function detectPlatform() {
	const hint =
		(navigator as Navigator & { userAgentData?: { platform?: string } }).userAgentData?.platform ??
		'';
	const ua = navigator.userAgent;
	if (/macOS/i.test(hint) || (/Macintosh|Mac OS/i.test(ua) && !/iPhone|iPad|iPod/i.test(ua)))
		return 'macos';
	if (/Linux|Chrome OS|X11/i.test(hint) || /Linux|X11/i.test(ua)) return 'linux';
	return 'windows';
}
