/** Sample content of the drawn window: made-up titles, since Maple ships no music and the mock has no album art. */
export type Source = 'youtube' | 'local';
export type Row = { title: string; artist: string; album: string; length: string; source: Source; video?: boolean };

export const rows: Row[] = [
	{ title: 'Low Tide', artist: 'Harbor Lights', album: 'Slack Water', length: '3:42', source: 'local' },
	{ title: 'Paper Boats', artist: 'Ines Marlow', album: 'Small Weather', length: '4:05', source: 'youtube', video: true },
	{ title: 'Northern Line', artist: 'The Quiet Hours', album: 'Last Train Home', length: '3:18', source: 'youtube' },
	{ title: 'Salt and Static', artist: 'Harbor Lights', album: 'Slack Water', length: '5:21', source: 'local' },
	{ title: 'Window Seat', artist: 'Ines Marlow', album: 'Small Weather', length: '2:57', source: 'youtube', video: true },
	{ title: 'Long Way Round', artist: 'Dune Parade', album: 'Heat Haze', length: '3:36', source: 'local' },
	{ title: 'Amber Hour', artist: 'The Quiet Hours', album: 'Last Train Home', length: '4:12', source: 'youtube' },
	{ title: 'Second Wind', artist: 'Dune Parade', album: 'Heat Haze', length: '3:09', source: 'local' }
];

/** Where a source shows its name, as the app does in the list. */
export const sourceLabel: Record<Source, string> = { youtube: 'YouTube Music', local: 'On this computer' };

/** A cover is drawn, never a picture: two flat colours and one simple shape. */
export type Art = { a: string; b: string; shape: 'note' | 'disc' | 'stripes' | 'sun' | 'split' | 'wave' | 'grid' };

const art: Record<string, Art> = {
	'Low Tide': { a: '#2a6f97', b: '#a9d6e5', shape: 'wave' },
	'Paper Boats': { a: '#f4a261', b: '#fff3e0', shape: 'sun' },
	'Northern Line': { a: '#264653', b: '#e9c46a', shape: 'stripes' },
	'Salt and Static': { a: '#6d597a', b: '#e0aaff', shape: 'grid' },
	'Window Seat': { a: '#e76f51', b: '#264653', shape: 'split' },
	'Long Way Round': { a: '#52b788', b: '#d8f3dc', shape: 'disc' },
	'Amber Hour': { a: '#e9a23b', b: '#7f4f24', shape: 'sun' },
	'Second Wind': { a: '#4361ee', b: '#caf0f8', shape: 'wave' },
	'Glass Houses': { a: '#8ecae6', b: '#023047', shape: 'split' },
	'Slow Fade': { a: '#ef476f', b: '#ffd6e0', shape: 'disc' },
	'Night Bus': { a: '#14213d', b: '#fca311', shape: 'stripes' },
	'Cold Coffee': { a: '#b08968', b: '#f1e3d3', shape: 'sun' },
	'Static Bloom': { a: '#7b2cbf', b: '#e0aaff', shape: 'wave' },
	'Late Checkout': { a: '#2d6a4f', b: '#b7e4c7', shape: 'grid' },
	'Paper Planes': { a: '#f77f00', b: '#fcbf49', shape: 'disc' },
	'Hollow Streets': { a: '#495057', b: '#dee2e6', shape: 'stripes' },
	Focus: { a: '#3a86ff', b: '#ffd166', shape: 'note' },
	'Road trip': { a: '#ef476f', b: '#ffd166', shape: 'sun' },
	Weekend: { a: '#06d6a0', b: '#073b4c', shape: 'split' },
	'Night drive': { a: '#3d348b', b: '#f7b801', shape: 'stripes' },
	'Sunday morning': { a: '#ffd166', b: '#ef476f', shape: 'sun' },
	'Deep work': { a: '#5e548e', b: '#e0b1cb', shape: 'grid' },
	'Rain sounds': { a: '#4a6fa5', b: '#c0d6df', shape: 'wave' },
	'Slack Water': { a: '#1d3557', b: '#a8dadc', shape: 'wave' },
	'Weekly Top 20': { a: '#5ca6a6', b: '#fafafa', shape: 'grid' }
};

const fallback: Art = { a: '#6c757d', b: '#dee2e6', shape: 'note' };

export const artOf = (title: string): Art => art[title] ?? fallback;

export const chips = ['All', 'Podcasts', 'Relax', 'Sleep', 'Romance', 'Sad', 'Energize', 'Party', 'Feel good', 'Workout', 'Commute', 'Focus'];

export const pinned = ['Focus', 'Road trip', 'Weekend', 'Night drive', 'Sunday morning', 'Deep work', 'Rain sounds'];

/** The tiles under the greeting: the first is the liked songs, which the app draws with a heart instead of a cover. */
export const tiles = [
	{ title: 'Liked songs', sub: 'Playlist', heart: true },
	{ title: 'Focus', sub: 'Playlist · You · 94 songs' },
	{ title: 'Low Tide', sub: 'Song · Harbor Lights' },
	{ title: 'Weekly Top 20', sub: 'Playlist · Chart · YouTube Charts' },
	{ title: 'Road trip', sub: 'Playlist · You · 41 songs' },
	{ title: 'Paper Boats', sub: 'Song · Ines Marlow' }
];

/** Quick picks run down in columns of four. */
export const picks: [string, string][] = [
	['Northern Line', 'The Quiet Hours'],
	['Salt and Static', 'Harbor Lights'],
	['Window Seat', 'Ines Marlow'],
	['Long Way Round', 'Dune Parade'],
	['Amber Hour', 'The Quiet Hours'],
	['Second Wind', 'Dune Parade'],
	['Glass Houses', 'Harbor Lights'],
	['Slow Fade', 'Ines Marlow'],
	['Night Bus', 'The Quiet Hours'],
	['Cold Coffee', 'Dune Parade'],
	['Static Bloom', 'Ines Marlow'],
	['Late Checkout', 'Harbor Lights'],
	['Paper Planes', 'Dune Parade'],
	['Hollow Streets', 'The Quiet Hours'],
	['Low Tide', 'Harbor Lights'],
	['Paper Boats', 'Ines Marlow']
];

export const shelf = ['Focus', 'Road trip', 'Weekend', 'Night drive', 'Sunday morning', 'Deep work', 'Rain sounds', 'Weekly Top 20', 'Slack Water'];
