import { useLocation } from '@tanstack/react-router';
import { useEffect } from 'react';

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

	useEffect(() => {
		// The home header's bar and the docs header's bar; the links live in different places in each. A layout
		// can mount after this effect (the docs route loads lazily), so set up again whenever the bars change.
		let bars: HTMLElement[] = [];
		let cleanups: (() => void)[] = [];
		let frame = 0;
		const apply = () => {
			frame = 0;
			const found = [document.querySelector<HTMLElement>('#nd-nav nav'), document.querySelector<HTMLElement>('#nd-subnav > div')].filter(
				(bar): bar is HTMLElement => bar !== null
			);
			if (found.length === bars.length && found.every((bar, index) => bar === bars[index])) return;
			cleanups.forEach((cleanup) => cleanup());
			bars = found;
			cleanups = bars.map((bar) => chip(bar, pathname));
		};
		apply();
		const watch = new MutationObserver(() => {
			if (!frame) frame = requestAnimationFrame(apply);
		});
		watch.observe(document.body, { childList: true, subtree: true });
		return () => {
			watch.disconnect();
			cancelAnimationFrame(frame);
			cleanups.forEach((cleanup) => cleanup());
		};
	}, [pathname]);

	return null;
}

function chip(bar: HTMLElement, pathname: string): () => void {
	const links = Array.from(bar.querySelectorAll<HTMLAnchorElement>('a:not(.nav-dl):not([href="/"])'));
	if (links.length === 0) return () => {};
	const mark = document.createElement('span');
	mark.className = 'nav-chip';
	mark.setAttribute('aria-hidden', 'true');
	bar.prepend(mark);
	links.forEach((link) => link.classList.add('nav-link'));

	const current = links.find((link) => {
		const href = link.getAttribute('href') ?? '';
		return pathname === href || pathname.startsWith(`${href}/`);
	});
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
	current?.setAttribute('data-current', '');
	place(current, false);

	const fine = matchMedia('(hover: hover) and (pointer: fine)');
	const onOver = (event: Event) => {
		const link = (event.target as Element).closest<HTMLAnchorElement>('.nav-link');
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
	return () => {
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
}
