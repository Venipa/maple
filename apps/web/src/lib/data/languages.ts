export const readme =
	'https://raw.githubusercontent.com/Venipa/maple/master/apps/desktop/README.md';

export const flags = new Map([
	['en-US', 'us'],
	['de', 'de'],
	['es', 'es'],
	['fr', 'fr'],
	['it', 'it'],
	['id', 'id'],
	['ja', 'jp'],
	['ru', 'ru'],
	['uk', 'ua'],
	['pl', 'pl'],
	['cs', 'cz'],
	['pt-BR', 'br'],
	['zh-CN', 'cn'],
	['tr', 'tr'],
	['sq', 'al'],
	['ko', 'kr'],
	['pt-PT', 'pt'],
	['vi', 'vn']
]);

export type Language = { code: string; name: string; flag: string; share: number; total?: number };

/**
 * The translation table as it stood when last copied from the README, served when GitHub cannot
 * be reached at build time. `locales` keeps the README order, which is the order the app lists them.
 */
export const fallback: { strings: number; done: number; languages: Language[]; locales: string[] } =
	{
		strings: 1342,
		done: 2,
		languages: [
			{ code: 'en-US', name: 'English', flag: 'us', share: 100 },
			{ code: 'tr', name: 'Türkçe', flag: 'tr', share: 100 },
			{ code: 'id', name: 'Bahasa Indonesia', flag: 'id', share: 99 },
			{ code: 'ko', name: '한국어', flag: 'kr', share: 99 },
			{ code: 'vi', name: 'Tiếng Việt', flag: 'vn', share: 93 },
			{ code: 'ru', name: 'Русский', flag: 'ru', share: 84 },
			{ code: 'de', name: 'Deutsch', flag: 'de', share: 77 },
			{ code: 'es', name: 'Español', flag: 'es', share: 77 },
			{ code: 'fr', name: 'Français', flag: 'fr', share: 77 },
			{ code: 'it', name: 'Italiano', flag: 'it', share: 77 },
			{ code: 'ja', name: '日本語', flag: 'jp', share: 77 },
			{ code: 'uk', name: 'Українська', flag: 'ua', share: 77 },
			{ code: 'pl', name: 'Polski', flag: 'pl', share: 77 },
			{ code: 'cs', name: 'Čeština', flag: 'cz', share: 77 },
			{ code: 'pt-BR', name: 'Português (Brasil)', flag: 'br', share: 77 },
			{ code: 'pt-PT', name: 'Português (Portugal)', flag: 'pt', share: 77 },
			{ code: 'zh-CN', name: '简体中文', flag: 'cn', share: 77 },
			{ code: 'sq', name: 'Shqip', flag: 'al', share: 77 }
		],
		locales: [
			'English',
			'Deutsch',
			'Español',
			'Français',
			'Italiano',
			'Bahasa Indonesia',
			'日本語',
			'한국어',
			'Русский',
			'Українська',
			'Polski',
			'Čeština',
			'Português (Brasil)',
			'Português (Portugal)',
			'简体中文',
			'Türkçe',
			'Shqip',
			'Tiếng Việt'
		]
	};
