import type { Server } from "./types";
export function pingClass(s: Server) {
  if (s.ping === null)
    return s.pingUpdatedAt || s.pingQuality === "bad" ? "ping-bad" : "unknown";
  if (s.ping <= 80) return "ping-good";
  return s.pingQuality === "bad" || s.ping >= 250 ? "ping-bad" : "ping-medium";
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
      "ping-good":
        s.pingFailures || (s.pingJitter ?? 0) >= 60
          ? "Низкая задержка"
          : "Стабильный",
      "ping-medium": "Средний",
      "ping-bad": "Нестабильный",
      unknown: "",
    }[pingClass(s)] || "";
  return `${method}: ${s.ping} мс · ${quality}${s.pingJitter != null ? ` · разброс ${s.pingJitter} мс` : ""}${s.pingFailures ? ` · без ответа ${s.pingFailures}/3` : ""}`;
}
