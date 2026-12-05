import { SiteLayout } from "@/components/site";
import { MenuPath } from "@/components/docs/menu-path";
import { parse, type Inline } from "@/lib/changelog";
import { repo } from "@/lib/data/links";
import { createFileRoute } from "@tanstack/react-router";
import source from "../../../desktop/CHANGELOG.md?raw";

export const Route = createFileRoute("/changelog")({
  head: () => ({ meta: [{ title: "Changelog · Maple" }] }),
  component: Changelog,
});

const releases = parse(source);
const long = new Intl.DateTimeFormat("en-US", {
  dateStyle: "long",
  timeZone: "UTC",
});

/** The tint of each Keep a Changelog heading; headings not listed stay muted. */
const tints: Record<string, string> = {
  added: "bg-emerald-500",
  changed: "bg-sky-500",
  fixed: "bg-amber-500",
  removed: "bg-rose-500",
  deprecated: "bg-rose-500",
};

function Line({ parts }: { parts: Inline[] }) {
  return parts.map((part, i) => {
    switch (part.kind) {
      case "code":
        return (
          <code
            key={i}
            className="rounded bg-fd-muted px-1 py-0.5 text-[0.85em]"
          >
            {part.text}
          </code>
        );
      case "strong":
        return <strong key={i}>{part.text}</strong>;
      case "link":
        return (
          <a key={i} href={part.href} className="underline underline-offset-4">
            {part.text}
          </a>
        );
      case "path":
        return <MenuPath key={i} steps={part.steps} />;
      default:
        return part.text;
    }
  });
}

function Changelog() {
  return (
    <SiteLayout>
      <main className="reading">
        <div className="reading-column">
          <h1 className="page-title">Changelog</h1>
          <p className="page-lede">
            Every release of Maple and what changed in it.
          </p>

          {releases.length ? (
            <div className="reading-body">
              {releases.map((release, index) => (
                <article
                  key={release.id}
                  id={release.id}
                  className="scroll-mt-24"
                >
                  <h2 className="heading">
                    <a href={`#${release.id}`}>{release.version}</a>
                  </h2>
                  <p className="small mt-1.5 flex flex-wrap gap-x-4 text-fd-muted-foreground">
                    {index === 0 && release.tag && <span>Latest</span>}
                    {release.date && (
                      <time dateTime={release.date}>
                        {long.format(new Date(release.date))}
                      </time>
                    )}
                    {release.tag && (
                      <a
                        href={release.tag}
                        className="underline-offset-4 hover:underline"
                      >
                        Release
                      </a>
                    )}
                    {release.compare && (
                      <a
                        href={release.compare}
                        className="underline-offset-4 hover:underline"
                      >
                        Diff
                      </a>
                    )}
                  </p>
                  <div className="mt-6 flex flex-col gap-6">
                    {release.intro.map((p, i) => (
                      <p key={i}>
                        <Line parts={p} />
                      </p>
                    ))}
                    {release.groups.map((group) => (
                      <section
                        key={group.title}
                        className="flex flex-col gap-2.5"
                      >
                        <h3 className="flex items-center gap-2.5 font-semibold">
                          <span
                            className={`size-2 rounded-full ${tints[group.title.toLowerCase()] ?? "bg-fd-muted-foreground"}`}
                          />
                          {group.title}
                        </h3>
                        <ul className="flex list-disc flex-col gap-2 pl-5 marker:text-fd-muted-foreground">
                          {group.items.map((item, i) => (
                            <li key={i}>
                              <Line parts={item} />
                            </li>
                          ))}
                        </ul>
                      </section>
                    ))}
                  </div>
                </article>
              ))}
            </div>
          ) : (
            <p className="reading-body text-fd-muted-foreground">
              The changelog couldn't be loaded. Read it on{" "}
              <a
                className="underline"
                href={`${repo}/blob/master/apps/desktop/CHANGELOG.md`}
              >
                GitHub
              </a>{" "}
              instead.
            </p>
          )}
        </div>

        {releases.length > 0 && (
          <nav aria-label="Releases" className="reading-index">
            {releases.map((release) => (
              <a key={release.id} href={`#${release.id}`}>
                {release.version}
              </a>
            ))}
          </nav>
        )}
      </main>
    </SiteLayout>
  );
}
