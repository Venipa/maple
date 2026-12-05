import { Stub } from '@/components/site';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/faq')({ component: () => <Stub title="FAQ" /> });
