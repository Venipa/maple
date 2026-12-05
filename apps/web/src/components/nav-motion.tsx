import { useLocation } from '@tanstack/react-router';
import { useEffect, useRef } from 'react';

/** The header's two moves, on every page. Past the first few pixels of scroll `html[data-scrolled]` is set,
 *  and the CSS draws the plain bar in to the island. A chip sits under the link of the current page and,
 *  with a mouse, slides to the link you point at. */
export function NavMotion() {
	const { pathname } = useLocation();

	useEffect(() => {
		let frame = 0;
		const set = () => {
			frame = 0;
			document.documentElement.toggleAttribute('data-scrolled', scrollY > 8);
		};
		const onScroll = () => {
			if (!frame) frame = requestAnimationFrame(set);
		};
		set();
		addEventListener('scroll', onScroll, { passive: true });
		return () => {
			removeEventListener('scroll', onScroll);
			cancelAnimationFrame(frame);
		};
	}, []);

	// One chip per bar for as long as the bar lives; a new path only moves it, so moving between sub-pages
	// never takes the chip down and puts it back (which blinked).
	const chips = useRef(new Map<HTMLElement, Chip>());
	const path = useRef(pathname);
	path.current = pathname;

	useEffect(() => {
		// The home header's bar and the docs header's bar; the links live in different places in each. A layout
		// can mount later (the docs route loads lazily), so watch for bars coming and going.
		const live = chips.current;
		const apply = () => {
			const found = [document.querySelector<HTMLElement>('#nd-nav nav'), document.querySelector<HTMLElement>('#nd-subnav > div')].filter(
				(bar): bar is HTMLElement => bar !== null
			);
			for (const [bar, controller] of live) {
				if (!found.includes(bar)) {
					controller.remove();
					live.delete(bar);
				}
			}
			for (const bar of found) {
				if (!live.has(bar)) live.set(bar, chip(bar, path.current));
			}
		};
		apply();
		// Mutation callbacks run before the next paint, so a header that remounts never shows without its chip.
		const watch = new MutationObserver(apply);
		watch.observe(document.body, { childList: true, subtree: true });
		return () => {
			watch.disconnect();
			live.forEach((controller) => controller.remove());
			live.clear();
		};
	}, []);

	useEffect(() => {
		chips.current.forEach((controller) => controller.go(pathname));
	}, [pathname]);

	return null;
}

type Chip = { go: (pathname: string) => void; remove: () => void };

function chip(bar: HTMLElement, pathname: string): Chip {
	const links = Array.from(bar.querySelectorAll<HTMLAnchorElement>('a:not(.nav-dl):not([href="/"])'));
	if (links.length === 0) return { go: () => {}, remove: () => {} };
	const mark = document.createElement('span');
	mark.className = 'nav-chip';
	mark.setAttribute('aria-hidden', 'true');
	bar.prepend(mark);

	const match = (path: string) =>
		links.find((link) => {
			const href = link.getAttribute('href') ?? '';
			return href.startsWith('/') && (path === href || path.startsWith(`${href}/`));
		});
	let current = match(pathname);
	const place = (link: HTMLAnchorElement | undefined, animate: boolean) => {
		links.forEach((each) => each.toggleAttribute('data-on', each === link));
		if (!link || link.offsetParent === null) {
			mark.style.opacity = '0';
			return;
		}
		const box = link.getBoundingClientRect();
		const base = bar.getBoundingClientRect();
		mark.toggleAttribute('data-instant', !animate);
		mark.style.opacity = '1';
		mark.style.width = `${box.width}px`;
		mark.style.transform = `translate(${box.left - base.left}px, ${box.top - base.top + (box.height - 32) / 2}px)`;
	};
	const markCurrent = () => links.forEach((link) => link.toggleAttribute('data-current', link === current));
	markCurrent();
	place(current, false);

	const fine = matchMedia('(hover: hover) and (pointer: fine)');
	const onOver = (event: Event) => {
		const link = links.find((each) => each.contains(event.target as Node));
		if (link && (fine.matches || event.type === 'focusin')) place(link, mark.style.opacity === '1');
	};
	const onLeave = () => place(current, true);
	const onFocusOut = (event: FocusEvent) => {
		if (!bar.contains(event.relatedTarget as Node)) place(current, true);
	};
	const resize = new ResizeObserver(() => place(current, false));
	resize.observe(bar);
	links.forEach((link) => resize.observe(link));
	void document.fonts.ready.then(() => place(current, false));
	bar.addEventListener('pointerover', onOver);
	bar.addEventListener('focusin', onOver);
	bar.addEventListener('pointerleave', onLeave);
	bar.addEventListener('focusout', onFocusOut);
	const go = (path: string) => {
		const next = match(path);
		if (next === current) return;
		current = next;
		markCurrent();
		place(current, mark.style.opacity === '1');
	};
	const remove = () => {
		resize.disconnect();
		bar.removeEventListener('pointerover', onOver);
		bar.removeEventListener('focusin', onOver);
		bar.removeEventListener('pointerleave', onLeave);
		bar.removeEventListener('focusout', onFocusOut);
		mark.remove();
		links.forEach((link) => {
			link.removeAttribute('data-on');
			link.removeAttribute('data-current');
		});
	};
	return { go, remove };
}
