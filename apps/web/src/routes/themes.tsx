import { Stub } from '@/components/site';
import { createFileRoute } from '@tanstack/react-router';

export const Route = createFileRoute('/themes')({ component: () => <Stub title="Themes" /> });
