import { MenuPath } from "@/components/docs/menu-path";
import { SiteLayout } from "@/components/site";
import { createFileRoute } from "@tanstack/react-router";
import { Accordion, Accordions } from "fumadocs-ui/components/accordion";
import { CodeBlock, Pre } from "fumadocs-ui/components/codeblock";
import type { ReactNode } from "react";

export const Route = createFileRoute("/faq")({
  head: () => ({
    meta: [
      { title: "FAQ · Maple" },
      {
        name: "description",
        content:
          "Fixes for the problems people run into most with Maple on macOS, Windows and Linux.",
      },
    ],
  }),
  component: Faq,
});

const a = "underline underline-offset-4";

const groups = ["Installing", "Signing in", "Settings"];
const slug = (title: string) => title.toLowerCase().replace(/\s+/g, "-");

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section id={slug(title)} className="flex scroll-mt-24 flex-col gap-5">
      <h2 className="heading">{title}</h2>
      <Accordions type="single" className="faq-list">
        {children}
      </Accordions>
    </section>
  );
}

/** Answers are paragraphs, so they get the same rhythm as the docs. */
function Answer({ children }: { children: ReactNode }) {
  return <div className="flex flex-col gap-3.5">{children}</div>;
}

function Faq() {
  return (
    <SiteLayout>
      <main className="reading">
        <div className="reading-column">
          <h1 className="page-title">Something's not working</h1>
          <p className="page-lede">
            The problems people run into most, and what fixes them. If yours
            isn't here, check the{" "}
            <a className={a} href="/docs/logs">
              log
            </a>
            . It usually names the culprit.
          </p>

          <div className="reading-body">
            <Group title="Installing">
              <Accordion
                id="macos-damaged"
                title="Why does macOS say Maple is damaged?"
              >
                <Answer>
                  <p>
                    It isn't. Maple isn't signed with an Apple developer
                    certificate yet, so macOS quarantines it. Clear the flag
                    once after installing.
                  </p>
                  <CodeBlock>
                    <Pre>
                      xattr -dr com.apple.quarantine /Applications/Maple.app
                    </Pre>
                  </CodeBlock>
                  <p>
                    Once in a while, macOS may show this dialog again even after
                    whitelisting the app. Run this command again to get rid of
                    it.
                  </p>
                </Answer>
              </Accordion>
              <Accordion
                id="windows-warning"
                title="Why does Windows warn about an unknown publisher?"
              >
                <p>
                  The Windows builds aren't code-signed yet. Until they are,
                  click <MenuPath steps={["More info", "Run anyway"]} /> the
                  first time.
                </p>
              </Accordion>
              <Accordion
                id="blank-window"
                title="Why is the window blank, or why won't Maple start?"
              >
                <Answer>
                  <p>
                    On Linux, Maple draws with Vulkan, and the Vulkan loader
                    alone isn't enough. You need a driver for your GPU, such as{" "}
                    <code>mesa-vulkan-drivers</code>, <code>vulkan-radeon</code>
                    , <code>vulkan-intel</code> or the proprietary NVIDIA
                    driver. Run <code>vulkaninfo --summary</code> to see whether
                    one works.
                  </p>
                  <p>
                    If Maple starts but feels sluggish,{" "}
                    <code>MAPLE_BLUR=0</code> turns off the lyric blur, edge
                    fades and visualizer.
                  </p>
                </Answer>
              </Accordion>
              <Accordion
                id="linux-no-sound"
                title="Why is there no sound on Linux?"
              >
                <Answer>
                  <p>
                    Maple plays through ALSA. If it says{" "}
                    <strong>Maple cannot reach your sound server</strong>,
                    you're missing the ALSA bridge to your sound server. Install{" "}
                    <code>pipewire-alsa</code> on PipeWire or{" "}
                    <code>pulseaudio-alsa</code> on PulseAudio, then restart
                    Maple. The AppImage doesn't bundle it either.
                  </p>
                  <p>
                    <strong>No sound output</strong> means the bridge is there
                    but your audio device didn't open. Check that it's connected
                    and that no other app holds it.
                  </p>
                </Answer>
              </Accordion>
            </Group>

            <Group title="Signing in">
              <Accordion
                id="sign-in-window"
                title="Why doesn't the sign-in window open on Linux?"
              >
                <p>
                  The login window for YouTube Music needs WebKitGTK, either{" "}
                  <code>webkit2gtk-4.1</code> or <code>4.0</code>. Without it
                  Maple shows <strong>Browser sign-in is unavailable</strong>{" "}
                  and offers cookie pasting instead. That works just as well.
                </p>
              </Accordion>
              <Accordion id="lastfm" title="Why won't Last.fm link?">
                <p>
                  Maple waits five minutes for Last.fm on{" "}
                  <code>127.0.0.1:8990</code>. Make sure that port is free, then
                  approve Maple in the browser before the time runs out. Last.fm
                  also needs your own API key and secret; see{" "}
                  <a className={a} href="/docs/scrobbling">
                    Scrobbling
                  </a>
                  .
                </p>
              </Accordion>
            </Group>

            <Group title="Settings">
              <Accordion
                id="settings-not-saved"
                title="Why don't my settings changes stick?"
              >
                <Answer>
                  <p>
                    You probably broke the formatting of settings.json. Maple
                    shows{" "}
                    <strong>Fix line N of settings.json to save changes</strong>{" "}
                    and won't save anything until you fix it. See{" "}
                    <a className={a} href="/docs/settings">
                      Settings file
                    </a>
                    .
                  </p>
                  <p>
                    If your settings are lost, the previous version is in{" "}
                    <code>maple.backup.json</code> next to settings.json.
                  </p>
                </Answer>
              </Accordion>
            </Group>

            <p className="mt-8">
              Still stuck? See{" "}
              <a className={a} href="/docs/help">
                Getting help
              </a>
              .
            </p>
          </div>
        </div>

        <nav aria-label="Topics" className="reading-index">
          {groups.map((title) => (
            <a key={title} href={`#${slug(title)}`}>
              {title}
            </a>
          ))}
        </nav>
      </main>
    </SiteLayout>
  );
}
