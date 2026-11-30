import { useEffect } from "react"
import { createPortal } from "react-dom"

import { useServerStatus } from "@/lib/use-server-status"

const OVERLAY_ATTR = "data-offline-overlay"

/**
 * Web mode: while the server is unreachable, shows a red "Offline" pill at the
 * top and greys out the whole UI (the app, open dialogs and popovers) and
 * makes it inert, so neither the pointer nor the keyboard reaches it.
 */
export function OfflineOverlay() {
  const { offline } = useServerStatus()

  useEffect(() => {
    if (!offline) return
    const greyed = [...document.body.children].filter(
      (el): el is HTMLElement =>
        el instanceof HTMLElement &&
        !el.hasAttribute(OVERLAY_ATTR) &&
        el.tagName !== "SCRIPT"
    )
    for (const el of greyed) {
      el.inert = true
      el.classList.add("opacity-50", "grayscale", "pointer-events-none")
    }
    return () => {
      for (const el of greyed) {
        el.inert = false
        el.classList.remove("opacity-50", "grayscale", "pointer-events-none")
      }
    }
  }, [offline])

  if (!offline) return null
  return createPortal(
    <div
      {...{ [OVERLAY_ATTR]: "" }}
      className="pointer-events-none fixed inset-x-0 top-2 z-[200] flex justify-center"
    >
      <div
        role="status"
        aria-live="polite"
        className="flex items-center gap-1.5 rounded-full border border-destructive/50 bg-background px-3 py-1 text-xs font-medium text-destructive shadow-md"
      >
        <span className="size-2 animate-pulse rounded-full bg-destructive" />
        Offline - reconnecting…
      </div>
    </div>,
    document.body
  )
}
