import { LinkIcon } from "lucide-react"
import type { ReactNode } from "react"

import { navigate } from "@/lib/router"

// A heading that links to itself (like GitHub README headings). The whole
// heading is the link, the link icon shows on hover and keyboard focus. `id`
// is the hash target; it goes on the heading unless `target` is given, in
// which case the element with that id (e.g. the section) is the target and
// `id` is optional.
export function AnchorHeading({
  as: Tag,
  id,
  target,
  label,
  className,
  children,
}: {
  as: "h2" | "h3"
  id?: string
  target?: string
  label: string
  className?: string
  children: ReactNode
}) {
  const hash = "#" + (target ?? id)
  return (
    <Tag id={id} className={className} data-anchor-heading="">
      <a
        href={hash}
        aria-label={`Link to ${label}`}
        className="heading-anchor"
        onClick={(e) => {
          if (
            e.defaultPrevented ||
            e.button !== 0 ||
            e.metaKey ||
            e.ctrlKey ||
            e.shiftKey ||
            e.altKey
          )
            return
          e.preventDefault()
          navigate(location.pathname + location.search + hash)
        }}
      >
        {children}
        <LinkIcon className="heading-anchor-icon" aria-hidden="true" />
      </a>
    </Tag>
  )
}
