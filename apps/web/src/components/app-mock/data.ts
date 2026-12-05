/** Sample content of the drawn window: made-up titles, since Maple ships no music and the mock has no album art. */
export type Source = 'youtube' | 'local';
export type Row = { title: string; artist: string; length: string; source: Source; video?: boolean };

export const rows: Row[] = [
	{ title: 'Low Tide', artist: 'Harbor Lights', length: '3:42', source: 'local' },
	{ title: 'Paper Boats', artist: 'Ines Marlow', length: '4:05', source: 'youtube', video: true },
	{ title: 'Northern Line', artist: 'The Quiet Hours', length: '3:18', source: 'youtube' },
	{ title: 'Salt and Static', artist: 'Harbor Lights', length: '5:21', source: 'local' },
	{ title: 'Window Seat', artist: 'Ines Marlow', length: '2:57', source: 'youtube', video: true },
	{ title: 'Long Way Round', artist: 'Dune Parade', length: '3:36', source: 'local' },
	{ title: 'Amber Hour', artist: 'The Quiet Hours', length: '4:12', source: 'youtube' },
	{ title: 'Second Wind', artist: 'Dune Parade', length: '3:09', source: 'local' }
];

export const playlists = ['Liked songs', 'Focus', 'Road trip', 'Weekend'];

/** Where a source shows its name, as the app does in the list. */
export const sourceLabel: Record<Source, string> = { youtube: 'YouTube Music', local: 'Your files' };
