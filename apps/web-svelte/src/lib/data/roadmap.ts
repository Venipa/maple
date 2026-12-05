/** One roadmap line. `issue` and `pull` link the discussion behind it, and the build crosses the line out once that issue closes as completed or that pull request merges. */
export type Entry = { text: string; issue?: number; pull?: number };

export type Area = { id: string; title: string; entries: Entry[] };

export const areas: Area[] = [
	{
		id: 'releases',
		title: 'Releases and packaging',
		entries: [
			{ text: 'Signed installers for Windows, macOS and Linux' },
			{ text: 'WinGet and Linux distribution packages' },
			{ text: 'Automatic updates' }
		]
	},
	{
		id: 'youtube',
		title: 'YouTube Music',
		entries: [
			{ text: 'SponsorBlock for YouTube Music' },
			{ text: 'A stats page with your top tracks, artists and listening time' }
		]
	},
	{
		id: 'sessions',
		title: 'Sessions',
		entries: [{ text: 'An official Maple Sessions server on its own domain' }]
	},
	{
		id: 'player',
		title: 'Player and interface',
		entries: [
			{
				text: 'Floating mini player windows with lyrics and controls that stay on top of other apps'
			},
			{ text: 'Customizable keyboard shortcuts' }
		]
	}
];
