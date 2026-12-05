import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

/** The public-domain track the page plays: the first 1:40 of Satie's Gymnopédie No. 1 (see the footer credit). */
export const TRACK = {
	src: '/gymnopedie-1.mp3',
	title: 'Gymnopédie No. 1',
	artist: 'Erik Satie',
	album: 'Gymnopédies',
	cover: '/cover-gymnopedies.webp',
	length: 100
};

/** Where each phrase of four bars starts in the recording, found from its loudest note onsets. */
export const PHRASES = [2.2, 11.0, 19.8, 28.6, 38.6, 46.2, 54.0, 64.7, 71.4, 81.4, 90.2];

export type PlayerState = {
	playing: boolean;
	time: number;
	toggle: () => void;
	seek: (to: number) => void;
	/** Fills `out` with 0..255 levels of the sound now playing; false when nothing plays. */
	listen: (out: Uint8Array) => boolean;
};

const Context = createContext<PlayerState | null>(null);

export function usePlayer(): PlayerState {
	const value = useContext(Context);
	if (!value) throw new Error('usePlayer needs a PlayerProvider');
	return value;
}

export function PlayerProvider({ children }: { children: ReactNode }) {
	const audio = useRef<HTMLAudioElement | null>(null);
	const analyser = useRef<AnalyserNode | null>(null);
	const [playing, setPlaying] = useState(false);
	const [time, setTime] = useState(0);

	useEffect(() => {
		const element = new Audio(TRACK.src);
		element.preload = 'none';
		audio.current = element;
		const on = () => setPlaying(true);
		const off = () => setPlaying(false);
		element.addEventListener('play', on);
		element.addEventListener('pause', off);
		element.addEventListener('ended', off);
		return () => {
			element.pause();
			element.removeEventListener('play', on);
			element.removeEventListener('pause', off);
			element.removeEventListener('ended', off);
		};
	}, []);

	useEffect(() => {
		if (!playing) return;
		let frame = 0;
		const step = () => {
			setTime(audio.current?.currentTime ?? 0);
			frame = requestAnimationFrame(step);
		};
		frame = requestAnimationFrame(step);
		return () => cancelAnimationFrame(frame);
	}, [playing]);

	const toggle = useCallback(() => {
		const element = audio.current;
		if (!element) return;
		if (!element.paused) return element.pause();
		if (!analyser.current) {
			try {
				const context = new AudioContext();
				const node = context.createAnalyser();
				node.fftSize = 2048;
				node.smoothingTimeConstant = 0.7;
				context.createMediaElementSource(element).connect(node);
				node.connect(context.destination);
				analyser.current = node;
			} catch {
				// Without Web Audio the track still plays; the visualizer keeps its recorded spectrum.
			}
		}
		void element.play().catch(() => setPlaying(false));
	}, []);

	const seek = useCallback((to: number) => {
		if (!audio.current) return;
		audio.current.currentTime = Math.min(Math.max(to, 0), TRACK.length - 0.1);
		setTime(audio.current.currentTime);
	}, []);

	const listen = useCallback((out: Uint8Array) => {
		if (!analyser.current || !audio.current || audio.current.paused) return false;
		analyser.current.getByteFrequencyData(out as Uint8Array<ArrayBuffer>);
		return true;
	}, []);

	const value = useMemo(() => ({ playing, time, toggle, seek, listen }), [playing, time, toggle, seek, listen]);
	return <Context.Provider value={value}>{children}</Context.Provider>;
}

export const clock = (seconds: number) => `${Math.floor(seconds / 60)}:${String(Math.floor(seconds % 60)).padStart(2, '0')}`;
