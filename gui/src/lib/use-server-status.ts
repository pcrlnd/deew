import { useEffect, useState } from "react"

import { OfflineDelay } from "@/lib/offline-delay"
import { inWeb, isServerConnected, subscribeConnection } from "@/lib/runner"

/** Web mode: true once the server has been unreachable for ~2 s. */
export function useServerStatus(): { offline: boolean } {
  const [offline, setOffline] = useState(false)
  useEffect(() => {
    if (!inWeb()) return
    // One instance for the hook's lifetime, so its state survives reconnects.
    const delay = new OfflineDelay(setOffline)
    const sync = () => delay.update(isServerConnected())
    sync()
    const unsubscribe = subscribeConnection(sync)
    return () => {
      unsubscribe()
      delay.dispose()
    }
  }, [])
  return { offline }
}
