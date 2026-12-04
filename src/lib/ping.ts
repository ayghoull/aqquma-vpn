import type { Server } from "./types";
export function pingClass(s: Server) {
  if (s.ping === null)
    return s.pingUpdatedAt || s.pingQuality === "bad" ? "ping-bad" : "unknown";
  if (s.ping <= 80) return "ping-good";
  return s.pingQuality === "bad" || s.ping >= 250 ? "ping-bad" : "ping-medium";
}
export function pingDescription(s: Server) {
  const method = s.isAuto
    ? "TCP до узлов группы напрямую"
    : "TCP до узла напрямую";
  if (s.ping === null)
    return `${method} · ${s.pingUpdatedAt ? "нет ответа" : "пинг не измерен"}`;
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
  return `${method} · ${s.ping} мс · ${quality}${s.pingJitter != null ? ` · разброс ${s.pingJitter} мс` : ""}${s.pingFailures ? ` · без ответа ${s.pingFailures}/3` : ""}`;
}
