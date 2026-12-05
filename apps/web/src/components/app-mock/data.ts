/** Sample content of the mock app: the public-domain works behind the covers in /public. */
export const albums = {
	gymnopedies: { title: 'Gymnopédies', artist: 'Erik Satie', year: '1888', cover: '/cover-gymnopedies.webp' },
	nocturnes: { title: 'Nocturnes', artist: 'Frédéric Chopin', year: '1846', cover: '/cover-nocturnes.webp' },
	bergamasque: { title: 'Suite bergamasque', artist: 'Claude Debussy', year: '1905', cover: '/cover-bergamasque.webp' },
	seasons: { title: 'The Four Seasons', artist: 'Antonio Vivaldi', year: '1725', cover: '/cover-seasons.webp' },
	peer: { title: 'Peer Gynt, Op. 46', artist: 'Edvard Grieg', year: '1875', cover: '/cover-peer-gynt.webp' },
	pictures: { title: 'Pictures at an Exhibition', artist: 'Modest Mussorgsky', year: '1874', cover: '/cover-pictures.webp' },
	airs: { title: 'Airs and Ballads', artist: 'Traditional', year: '1912', cover: '/cover-airs.webp' }
} as const;

export type Source = 'youtube' | 'local';
export type Row = { title: string; artist: string; album: keyof typeof albums; length: string; source: Source; video?: boolean };

export const rows: Row[] = [
	{ title: 'Gymnopédie No. 1', artist: 'Erik Satie', album: 'gymnopedies', length: '3:03', source: 'local' },
	{ title: 'Clair de lune', artist: 'Claude Debussy', album: 'bergamasque', length: '5:12', source: 'youtube', video: true },
	{ title: 'Nocturne in E-flat, Op. 9 No. 2', artist: 'Frédéric Chopin', album: 'nocturnes', length: '4:31', source: 'youtube' },
	{ title: 'Morning Mood', artist: 'Edvard Grieg', album: 'peer', length: '3:40', source: 'local' },
	{ title: 'Spring, Allegro', artist: 'Antonio Vivaldi', album: 'seasons', length: '3:21', source: 'youtube', video: true },
	{ title: 'Promenade', artist: 'Modest Mussorgsky', album: 'pictures', length: '1:34', source: 'local' },
	{ title: 'The Water Is Wide', artist: 'Traditional', album: 'airs', length: '2:58', source: 'local' }
];

export const playlists = ['Quiet Hours', 'Rainy Windows', 'Long Drives', 'Morning Light', 'Evening Studies'];
