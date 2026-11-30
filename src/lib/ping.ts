import type { Server } from "./types";
export function pingClass(s: Server) {
  if (s.pingQuality) return `ping-${s.pingQuality}`;
  if (s.ping === null) return s.pingUpdatedAt ? "ping-bad" : "unknown";
  return s.ping >= 250
    ? "ping-bad"
    : s.ping >= 120
      ? "ping-medium"
      : "ping-good";
}
export function pingDescription(s: Server) {
  if (s.ping === null)
    return s.pingUpdatedAt ? "Сервер не ответил" : "Пинг не измерен";
  const method =
    s.latencyKind === "quic"
      ? "QUIC / HTTPS"
      : s.latencyKind === "proxy"
        ? "HTTPS"
        : "TCP";
  const quality =
    {
      "ping-good": "Стабильный",
      "ping-medium": "Средний",
      "ping-bad": "Нестабильный",
    }[pingClass(s)] || "";
  return `${method}: ${s.ping} мс · ${quality}${s.pingJitter != null ? ` · разброс ${s.pingJitter} мс` : ""}${s.pingFailures ? ` · без ответа ${s.pingFailures}/3` : ""}`;
}
