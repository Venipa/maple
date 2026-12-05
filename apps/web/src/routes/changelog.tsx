import { Stub } from '@/components/site';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/changelog')({ component: () => <Stub title="Changelog" /> });
