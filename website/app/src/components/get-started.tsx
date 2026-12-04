import { DownloadIcon, HammerIcon } from "lucide-react"
import type { ReactNode } from "react"

import { AppleIcon, LinuxIcon, WindowsIcon } from "@/components/brand-icons"
import { CopyBlock } from "@/components/copy-block"
import { buttonVariants } from "@/components/ui/button"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { LATEST, type Platform } from "@/lib/platform"

function Panel({
  title,
  desc,
  children,
}: {
  title: string
  desc: string
  children: ReactNode
}) {
  return (
    <div className="border bg-card text-card-foreground">
      <div className="border-b p-4 max-[239px]:p-2">
        <h3 className="text-base font-semibold">{title}</h3>
        <p className="text-sm text-muted-foreground">{desc}</p>
      </div>
      <div className="flex flex-col gap-4 p-4 max-[239px]:p-2">{children}</div>
    </div>
  )
}

function Note({ children }: { children: ReactNode }) {
  return <p className="text-sm text-muted-foreground">{children}</p>
}

function Code({ children }: { children: ReactNode }) {
  return (
    <code className="bg-muted px-1 py-0.5 font-mono text-[0.85em] text-foreground">
      {children}
    </code>
  )
}

function Step({
  n,
  title,
  desc,
  children,
}: {
  n: number
  title: string
  desc?: ReactNode
  children: ReactNode
}) {
  return (
    <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
      <div className="flex min-w-0 items-start gap-3">
        <span
          aria-hidden="true"
          className="flex size-5 shrink-0 items-center justify-center border bg-muted text-[11px] leading-none font-medium tabular-nums"
        >
          {n}
        </span>
        <div className="min-w-0">
          <p className="text-sm font-medium">{title}</p>
          {desc ? (
            <p className="text-sm text-muted-foreground">{desc}</p>
          ) : null}
        </div>
      </div>
      <div className="min-w-0 sm:w-72 sm:shrink-0">{children}</div>
    </div>
  )
}

const tok = {
  prog: "font-bold text-cyan-700 dark:text-cyan-400",
  flag: "text-green-700 dark:text-green-400",
  val: "text-amber-700 dark:text-amber-300",
  pipe: "text-muted-foreground",
}

function Tok({ k, children }: { k: keyof typeof tok; children: string }) {
  return <span className={tok[k]}>{children}</span>
}

function InstallScript({
  command,
  desc,
  children,
}: {
  command: string
  desc: string
  children: ReactNode
}) {
  return (
    <div className="flex flex-col gap-2">
      <div>
        <p className="text-sm font-semibold">Install script</p>
        <p className="text-sm text-muted-foreground">{desc}</p>
      </div>
      <CopyBlock text={command} label="install script command" wrap>
        {children}
      </CopyBlock>
      <p className="mt-1 text-xs text-muted-foreground">or step by step:</p>
    </div>
  )
}

function cliButton(file: string) {
  return (
    <a
      href={LATEST + file}
      className={buttonVariants({
        size: "lg",
        className:
          "w-full max-[239px]:h-auto max-[239px]:min-h-9 max-[239px]:py-1",
      })}
    >
      <DownloadIcon />
      {file}
    </a>
  )
}

export function GetStarted({ platform }: { platform: Platform }) {
  return (
    <Tabs
      defaultValue={
        platform === "linux" || platform === "macos" ? platform : "windows"
      }
    >
      <TabsList
        aria-label="Platform"
        className="grid h-auto! w-full max-w-full grid-cols-2 gap-0.5 max-[239px]:grid-cols-1 sm:inline-flex sm:w-fit sm:gap-0"
      >
        <TabsTrigger
          value="windows"
          className="platform-tab platform-tab-windows h-8 px-3"
        >
          <WindowsIcon className="size-3.5" /> Windows
        </TabsTrigger>
        <TabsTrigger
          value="linux"
          className="platform-tab platform-tab-linux h-8 px-3"
        >
          <LinuxIcon className="size-4" /> Linux
        </TabsTrigger>
        <TabsTrigger
          value="macos"
          className="platform-tab platform-tab-macos h-8 px-3"
        >
          <AppleIcon className="size-4" /> macOS
        </TabsTrigger>
        <TabsTrigger
          value="source"
          className="platform-tab platform-tab-source h-8 px-3"
        >
          <HammerIcon /> <span className="sm:hidden">Source</span>
          <span className="hidden sm:inline">Build from source</span>
        </TabsTrigger>
      </TabsList>

      <TabsContent value="windows">
        <Panel
          title="Windows 10 / 11"
          desc="Standalone builds for 64-bit Windows."
        >
          <InstallScript
            command="irm https://deew.app/install.ps1 | iex"
            desc="Run in PowerShell. Installs deew into %LOCALAPPDATA%\Programs\deew, asks about the GUI, the Web UI and a Desktop shortcut, and adds deew to your PATH."
          >
            <Tok k="prog">irm</Tok>{" "}
            <Tok k="val">https://deew.app/install.ps1</Tok>{" "}
            <Tok k="pipe">|</Tok> <Tok k="prog">iex</Tok>
          </InstallScript>
          <Step n={1} title="Download the CLI">
            {cliButton("deew.exe")}
          </Step>
          <Step
            n={2}
            title="Get the GUI and Web UI"
            desc="downloads deew-gui.exe and deew-web.exe next to deew"
          >
            <CopyBlock text="deew.exe -u all" label="update all command" />
          </Step>
          <Step n={3} title="Get the tools" desc="Everything except DEE">
            <CopyBlock text="deew.exe -gt" label="get tools command" />
          </Step>
        </Panel>
      </TabsContent>

      <TabsContent value="linux">
        <Panel title="Linux" desc="Standalone binaries for x86-64 Linux.">
          <InstallScript
            command="curl -fsSL https://deew.app/install | sh"
            desc="Installs deew into ~/.local/share/deew, asks about the GUI and the Web UI, and adds deew to your PATH."
          >
            <Tok k="prog">curl</Tok> <Tok k="flag">-fsSL</Tok>{" "}
            <Tok k="val">https://deew.app/install</Tok> <Tok k="pipe">|</Tok>{" "}
            <Tok k="prog">sh</Tok>
          </InstallScript>
          <Step n={1} title="Download the CLI">
            {cliButton("deew")}
          </Step>
          <Step n={2} title="Make it executable">
            <CopyBlock text="chmod +x deew" label="chmod command" />
          </Step>
          <Step
            n={3}
            title="Get the GUI and Web UI"
            desc={
              <>
                downloads deew-gui and deew-web next to deew, already executable
                <br />
                The GUI needs the WebKitGTK runtime:{" "}
                <Code>libwebkit2gtk-4.1-0</Code> on Debian/Ubuntu,{" "}
                <Code>webkit2gtk4.1</Code> on Fedora,{" "}
                <Code>webkit2gtk-4.1</Code> on Arch.
              </>
            }
          >
            <CopyBlock text="deew -u all" label="update all command" />
          </Step>
          <Step n={4} title="Get the tools" desc="Everything except DEE">
            <CopyBlock text="deew -gt" label="get tools command" />
          </Step>
        </Panel>
      </TabsContent>

      <TabsContent value="macos">
        <Panel
          title="macOS"
          desc="Universal binaries for Apple silicon and Intel."
        >
          <InstallScript
            command="curl -fsSL https://deew.app/install | sh"
            desc="Installs deew into ~/Library/Application Support/deew and the GUI into /Applications, asks about the GUI and the Web UI, and adds deew to your PATH."
          >
            <Tok k="prog">curl</Tok> <Tok k="flag">-fsSL</Tok>{" "}
            <Tok k="val">https://deew.app/install</Tok> <Tok k="pipe">|</Tok>{" "}
            <Tok k="prog">sh</Tok>
          </InstallScript>
          <Step n={1} title="Download the CLI">
            {cliButton("deew-macos")}
          </Step>
          <Step n={2} title="Make it executable">
            <CopyBlock text="chmod +x deew-macos" label="chmod command" />
          </Step>
          <Step
            n={3}
            title="Get the GUI and Web UI"
            desc="deew-gui.app and deew-web-macos next to deew, already executable"
          >
            <CopyBlock text="deew-macos -u all" label="update all command" />
          </Step>
          <Step n={4} title="Get the tools" desc="Everything except DEE">
            <CopyBlock text="deew-macos -gt" label="get tools command" />
          </Step>
          <Note>On Apple silicon the macOS DEE tools need Rosetta 2.</Note>
        </Panel>
      </TabsContent>

      <TabsContent value="source">
        <Panel
          title="Build from source"
          desc="Works on Windows, Linux and macOS with a Rust toolchain."
        >
          <CopyBlock text="cargo install deew" label="cargo install command" />
        </Panel>
      </TabsContent>
    </Tabs>
  )
}
