import { AnchorHeading } from "@/components/anchor-heading"
import { CircleCheckIcon, DownloadIcon, ExternalLinkIcon } from "lucide-react"

import {
  AppleIcon,
  GithubIcon,
  KofiIcon,
  LinuxIcon,
  MoneroIcon,
  WindowsIcon,
} from "@/components/brand-icons"
import { CopyBlock } from "@/components/copy-block"
import { ExternalLink, Link } from "@/components/link"
import { GetStarted } from "@/components/get-started"
import { Badge } from "@/components/ui/badge"
import { buttonVariants } from "@/components/ui/button"
import { Separator } from "@/components/ui/separator"
import { features } from "@/features"
import { detectPlatform, KOFI, LATEST, RELEASES, REPO } from "@/lib/platform"

function DownloadButton({
  platform,
}: {
  platform: ReturnType<typeof detectPlatform>
}) {
  const known = platform !== "other"
  const file =
    platform === "windows"
      ? "deew.exe"
      : platform === "macos"
        ? "deew-macos"
        : "deew"
  const href = known ? LATEST + file : RELEASES
  const label = !known
    ? "Download"
    : platform === "windows"
      ? "Download for Windows"
      : platform === "macos"
        ? "Download for macOS"
        : "Download for Linux"
  const Icon = !known
    ? DownloadIcon
    : platform === "windows"
      ? WindowsIcon
      : platform === "macos"
        ? AppleIcon
        : LinuxIcon
  // A known platform gets a direct file download (same tab); otherwise the
  // releases page opens in a new tab.
  const Anchor = known ? "a" : ExternalLink
  return (
    <Anchor
      href={href}
      className={buttonVariants({
        size: "lg",
        className:
          "h-11 max-w-full px-5 text-sm whitespace-normal! max-[239px]:h-auto max-[239px]:min-h-11 max-[239px]:w-full max-[239px]:px-3 max-[239px]:py-2",
      })}
    >
      <Icon className="size-5" />
      {label}
    </Anchor>
  )
}

export default function App() {
  const platform = detectPlatform()

  return (
    <div>
      <header className="border-b">
        <div className="mx-auto grid max-w-6xl items-center gap-10 px-4 py-10 max-[239px]:px-2 sm:px-6 sm:py-16 lg:grid-cols-2">
          <div className="min-w-0">
            <div className="flex items-center gap-4 max-[239px]:gap-2">
              <img
                src="logo.svg"
                alt="deew logo"
                width={640}
                height={640}
                className="size-14 shrink-0 max-[239px]:size-8 sm:size-20"
              />
              <h1 className="min-w-0 text-2xl font-semibold tracking-tight break-words max-[239px]:text-base sm:text-4xl">
                Dolby Encoding Engine Wrapper
              </h1>
            </div>
            <p className="mt-6 max-w-xl text-base text-muted-foreground sm:text-lg">
              A fast CLI and GUI for{" "}
              <b className="text-foreground">Dolby Encoding Engine</b>. deew
              prepares your audio with <b className="text-foreground">ffmpeg</b>
              , <b className="text-foreground">truehdd</b> and{" "}
              <b className="text-foreground">harletty</b> and encodes it to DD,
              DDP, TrueHD, AC4 and AAC, including Atmos.
            </p>
            <div className="mt-8 flex flex-wrap gap-3">
              <DownloadButton platform={platform} />
              <ExternalLink
                href={REPO}
                className={buttonVariants({
                  size: "lg",
                  variant: "outline",
                  className:
                    "h-11 max-w-full px-5 text-sm whitespace-normal! max-[239px]:h-auto max-[239px]:min-h-11 max-[239px]:w-full max-[239px]:px-3 max-[239px]:py-2",
                })}
              >
                <GithubIcon className="size-5" />
                View on GitHub
              </ExternalLink>
            </div>
            <p className="mt-4 text-sm">
              <ExternalLink
                className="text-muted-foreground underline underline-offset-4 hover:text-foreground"
                href={RELEASES}
              >
                All releases &amp; changelogs
              </ExternalLink>
            </p>
          </div>
          <figure className="min-w-0 border bg-card p-2">
            <img
              src="terminal.gif"
              alt="Animated terminal recording of deew encoding several files in parallel"
              width={1402}
              height={1290}
              className="block h-auto w-full"
              fetchPriority="high"
            />
          </figure>
        </div>
      </header>

      <main className="mx-auto max-w-6xl px-4 max-[239px]:px-2 sm:px-6">
        <section
          id="features"
          aria-labelledby="features-h"
          className="py-12 sm:py-16"
        >
          <AnchorHeading
            as="h2"
            id="features-h"
            target="features"
            label="Features"
            className="text-2xl font-semibold tracking-tight"
          >
            Features
          </AnchorHeading>
          <p className="mt-2 text-muted-foreground">
            Everything deew does in the background so you don't have to fight
            DEE's command line tools.
          </p>
          <ul className="mt-6 gap-x-10 lg:columns-2">
            {features.map((f) => (
              <li
                key={f.text}
                className="mb-4 flex break-inside-avoid items-start gap-3"
              >
                <CircleCheckIcon className="mt-0.5 size-5 shrink-0 text-primary dark:text-blue-400" />
                <div className="min-w-0 text-sm">
                  <p>
                    {f.text}
                    {f.link && (
                      <>
                        {" "}
                        {/^https?:/.test(f.link.href) ? (
                          <ExternalLink
                            className="font-medium text-primary underline underline-offset-4 dark:text-blue-400"
                            href={f.link.href}
                          >
                            {f.link.label}
                          </ExternalLink>
                        ) : (
                          <Link
                            className="font-medium text-primary underline underline-offset-4 dark:text-blue-400"
                            href={f.link.href}
                          >
                            {f.link.label}
                          </Link>
                        )}
                      </>
                    )}
                  </p>
                  {f.sub && (
                    <ul className="mt-2 list-disc space-y-1 pl-5 text-muted-foreground">
                      {f.sub.map((s) => (
                        <li key={s}>{s}</li>
                      ))}
                    </ul>
                  )}
                </div>
              </li>
            ))}
          </ul>
        </section>

        <Separator />

        <section
          id="get-started"
          aria-labelledby="get-started-h"
          className="py-12 sm:py-16"
        >
          <AnchorHeading
            as="h2"
            id="get-started-h"
            target="get-started"
            label="Get started"
            className="text-2xl font-semibold tracking-tight"
          >
            Get started
          </AnchorHeading>
          <p className="mt-2 mb-6 max-w-2xl text-muted-foreground">
            deew ships as standalone builds for{" "}
            <b className="text-foreground">Windows</b>,{" "}
            <b className="text-foreground">Linux</b> and{" "}
            <b className="text-foreground">macOS</b>, both as a command line
            tool and as a desktop GUI. You can also build it from source.
          </p>

          <GetStarted platform={platform} />

          <div className="mt-6 border bg-card text-card-foreground">
            <div className="border-b p-4 max-[239px]:p-2">
              <AnchorHeading
                as="h3"
                id="requirements"
                label="Requirements"
                className="text-base font-semibold"
              >
                Requirements
              </AnchorHeading>
              <p className="text-sm text-muted-foreground">
                deew drives these tools, so they need to be installed.
              </p>
            </div>
            <div className="flex flex-col gap-4 p-4 max-[239px]:p-2 sm:flex-row sm:items-center sm:justify-between">
              <ul className="flex flex-wrap gap-2">
                {[
                  { label: "ffmpeg" },
                  { label: "ffprobe" },
                  {
                    label: "Dolby Encoding Engine 6.7",
                    href: "https://customer.dolby.com/content-creation-and-delivery/dolby-encoding-engine-v670",
                  },
                  {
                    label: "truehdd",
                    href: "https://github.com/truehdd/truehdd",
                  },
                  {
                    label: "harletty",
                    href: "https://github.com/harletty/harletty-bridge",
                  },
                  {
                    label: "dee_shim",
                    href: "https://github.com/truehdd/dee-shim",
                  },
                ].map(({ label, href }) => (
                  <li key={label} className="max-w-full min-w-0">
                    {href ? (
                      <Badge
                        variant="outline"
                        className="h-6 max-w-full px-2.5 text-sm max-[239px]:h-auto max-[239px]:min-h-6 max-[239px]:break-all max-[239px]:whitespace-normal!"
                        render={<ExternalLink href={href} />}
                      >
                        {label}
                        <ExternalLinkIcon
                          className="size-3"
                          aria-hidden="true"
                        />
                      </Badge>
                    ) : (
                      <Badge
                        variant="outline"
                        className="h-6 max-w-full px-2.5 text-sm max-[239px]:h-auto max-[239px]:min-h-6 max-[239px]:break-all max-[239px]:whitespace-normal!"
                      >
                        {label}
                      </Badge>
                    )}
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </section>

        <Separator />

        <section
          id="donate"
          aria-labelledby="donate-h"
          className="py-12 sm:py-16"
        >
          <AnchorHeading
            as="h2"
            id="donate-h"
            target="donate"
            label="Donate"
            className="text-2xl font-semibold tracking-tight"
          >
            Donate
          </AnchorHeading>
          <p className="mt-2 mb-6 max-w-2xl text-muted-foreground">
            If you like deew, you can support the people behind it on Ko-fi or
            with Monero.
          </p>

          <div className="border bg-card text-card-foreground">
            <div className="flex flex-col gap-3 border-b p-4 max-[239px]:p-2">
              <p className="text-sm font-medium">pcroland</p>
              <ExternalLink
                className="inline-flex w-fit items-center gap-2 text-sm text-muted-foreground underline-offset-4 hover:text-foreground hover:underline"
                href={KOFI}
              >
                <KofiIcon className="size-4 shrink-0 text-[#ff6433]" />
                Ko-fi
                <ExternalLinkIcon className="size-3" aria-hidden="true" />
              </ExternalLink>
              <div className="flex flex-col gap-2">
                <p className="flex items-start gap-2 text-sm text-muted-foreground">
                  <MoneroIcon className="mt-0.5 size-4 shrink-0 text-[#ff6600]" />
                  Monero
                </p>
                <CopyBlock
                  text="42pcroLMNqQbs87sSuNNTk8E8XHD88NhnSAx3exA3s1mHWAAyKH1oBw7dScYVRx3VJhUZT96QZNeo9Uw2qL72kwoHxVBXmL"
                  label="pcroland Monero address"
                  wrap
                />
              </div>
            </div>
            <div className="flex flex-col gap-3 p-4 max-[239px]:p-2">
              <p className="text-sm font-medium">
                rainbaby (developer of truehdd and dee_shim)
              </p>
              <div className="flex flex-col gap-2">
                <p className="flex items-start gap-2 text-sm text-muted-foreground">
                  <MoneroIcon className="mt-0.5 size-4 shrink-0 text-[#ff6600]" />
                  Monero
                </p>
                <CopyBlock
                  text="47BgNcwYCWhSHB3WMd7CPLX3Yb4Kz8TCsGJaUmX7KqG895UKvixks6yje3GSa489XR97FLQMcUaSacAHbMbF2xWz7dvyX9U"
                  label="rainbaby Monero address"
                  wrap
                />
              </div>
            </div>
          </div>
        </section>
      </main>
    </div>
  )
}
