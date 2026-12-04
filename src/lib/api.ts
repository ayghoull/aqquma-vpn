import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Snapshot, Server, LogEntry } from "./types";
export const native = isTauri();
export const empty: Snapshot = {
  status: "disconnected",
  selectedId: null,
  connectedAt: null,
  subscription: null,
  preferences: {
    mode: "tun",
    autostart: true,
    startupToTray: true,
    connectOnAutostart: true,
    pingOnStartup: true,
    autoRefreshSubscription: true,
    closeToTray: true,
    reduceMotion: false,
    autoReconnect: true,
    autoCheckUpdates: true,
    autoUpdate: false,
    sendDiagnostics: false,
    recordConnections: false,
    favorites: [],
    serverSort: "subscription",
    soundProfile: "air",
    accent: "teal",
    routing: {
      preset: "smart",
      blockAds: false,
      torrentDirect: true,
      allowLan: true,
      tunStack: "system",
      custom: [],
      appMode: "off",
      apps: [],
    },
  },
  downloadSpeed: 0,
  uploadSpeed: 0,
  downloadTotal: 0,
  uploadTotal: 0,
  coreVersion: "sing-box 1.14.6",
  error: null,
  verified: false,
  connectionWarning: null,
  userLocation: {
    lat: 55.7558,
    lng: 37.6173,
    label: "Москва",
    source: "fixed",
    accuracyM: null,
    updatedAt: 0,
  },
  connectionGeneration: 0,
  logs: [],
  network: null,
  routingCatalogVersion: "",
};
export async function call<T = Snapshot>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!native)
    throw new Error(
      "Подключение и системные функции доступны в Windows-приложении.",
    );
  return invoke<T>(command, args);
}
export async function subscribe(
  callback: (s: Snapshot) => void,
  onMetrics: (m: Partial<Snapshot>) => void,
  onLog: (entry: LogEntry) => void,
  onUpdate: (version: string) => void,
) {
  if (!native) return () => {};
  const off = await Promise.all([
    listen<Snapshot>("vpn-state", (event) => callback(event.payload)),
    listen<Partial<Snapshot>>("vpn-metrics", (event) =>
      onMetrics(event.payload),
    ),
    listen<LogEntry>("vpn-log", (event) => onLog(event.payload)),
    listen<{ version: string }>("app-update-available", (event) =>
      onUpdate(event.payload.version),
    ),
  ]);
  return () => off.forEach((fn) => fn());
}
export function checkSubscriptionURL(value: string) {
  let u: URL;
  try {
    u = new URL(value.trim());
  } catch {
    throw new Error("Вставьте HTTPS-ссылку подписки AQQUMA VPN.");
  }
  if (
    u.protocol !== "https:" ||
    u.hostname !== "sub.aqquma.online" ||
    (u.port && u.port !== "443") ||
    u.username ||
    u.password ||
    u.search ||
    u.hash ||
    !/^\/(sub\/)?[A-Za-z0-9_-]{16,256}$/.test(u.pathname)
  )
    throw new Error(
      "Принимаются только подписки https://sub.aqquma.online. Сторонние ссылки и отдельные ключи не поддерживаются.",
    );
  return u.href;
}
export const demoServers: Server[] = [
  {
    id: "fi",
    name: "Финляндия",
    country: "FI",
    city: "Хельсинки",
    lat: 60.17,
    lng: 24.94,
    protocol: "VLESS · REALITY",
    ping: null,
    latencyKind: "tcp",
    load: null,
  },
  {
    id: "de",
    name: "Германия",
    country: "DE",
    city: "Франкфурт",
    lat: 50.11,
    lng: 8.68,
    protocol: "VLESS · REALITY",
    ping: null,
    latencyKind: "tcp",
    load: null,
  },
  {
    id: "nl",
    name: "Нидерланды",
    country: "NL",
    city: "Амстердам",
    lat: 52.37,
    lng: 4.9,
    protocol: "HYSTERIA2",
    ping: null,
    latencyKind: "udp",
    load: null,
  },
  {
    id: "us",
    name: "США",
    country: "US",
    city: "Нью-Йорк",
    lat: 40.71,
    lng: -74.0,
    protocol: "TROJAN",
    ping: null,
    latencyKind: "tcp",
    load: null,
  },
  {
    id: "jp",
    name: "Япония",
    country: "JP",
    city: "Токио",
    lat: 35.68,
    lng: 139.69,
    protocol: "SHADOWSOCKS",
    ping: null,
    latencyKind: "tcp",
    load: null,
  },
];
export function bytes(n: number) {
  if (n <= 0) return "0 Б";
  const i = Math.min(Math.floor(Math.log(n) / Math.log(1024)), 4);
  return `${(n / 1024 ** i).toLocaleString("ru-RU", { maximumFractionDigits: i > 0 ? 1 : 0 })} ${["Б", "КБ", "МБ", "ГБ", "ТБ"][i]}`;
}
export function duration(seconds: number) {
  const s = Math.max(0, seconds);
  return `${Math.floor(s / 3600)
    .toString()
    .padStart(2, "0")}:${Math.floor((s / 60) % 60)
    .toString()
    .padStart(2, "0")}:${Math.floor(s % 60)
    .toString()
    .padStart(2, "0")}`;
}
