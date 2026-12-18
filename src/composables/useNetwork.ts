import type { Ref } from 'vue'
import type { Network } from '@/bindings/Network'
import type { NetworkKind } from '@/bindings/NetworkKind'
import type { Reach } from '@/bindings/Reach'
import { useRustValue } from './useRustValue'

/** The connection the menu bar shows, or `null` while nothing is connected. */
export function useNetwork(): Ref<Network | null> {
  return useRustValue<Network | null>('network-changed', 'network', null)
}

const KINDS: Record<NetworkKind, string> = {
  wifi: 'Wi-Fi',
  ethernet: 'Ethernet',
  cellular: 'Mobile data',
  other: 'Network',
}

const REACHES: Record<Reach, string> = {
  internet: 'Connected',
  limited: 'Limited access',
  local: 'No internet',
}

/** What the panel and screen readers say about a connection. */
export interface NetworkText {
  name: string
  /** `null` when the name already says it, as Windows names a cable "Ethernet". */
  kind: string | null
  reach: string
  signal: number | null
}

export function networkText(network: Network | null): NetworkText {
  if (!network) {
    return { name: 'Not connected', kind: null, reach: 'No network', signal: null }
  }
  const kind = KINDS[network.kind]
  return {
    name: network.name ?? kind,
    kind: network.name === null || network.name === kind ? null : kind,
    reach: REACHES[network.reach],
    signal: network.signal,
  }
}

/** All of it in one line, for screen readers. */
export function networkLabel(network: Network | null): string {
  if (!network) {
    return 'Network, not connected'
  }
  const text = networkText(network)
  const signal = text.signal === null ? null : `signal ${text.signal} of 5`
  return [text.name, text.kind, text.reach, signal].filter((part) => part !== null).join(', ')
}
