import { Landing } from '@/components/landing/Landing';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/')({
	component: Landing,
	head: () => ({ meta: [{ title: 'Maple: YouTube Music and your own files, in one native app' }] })
});
