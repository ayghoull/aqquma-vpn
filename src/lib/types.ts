export interface Server {
  id: string;
  name: string;
  country: string;
  city: string;
  lat: number;
  lng: number;
  protocol: string;
  ping: number | null;
  latencyKind: string;
  pingQuality?: "good" | "medium" | "bad" | "";
  pingJitter?: number | null;
  pingFailures?: number;
  pingUpdatedAt?: number | null;
  load: number | null;
}
export interface Subscription {
  title: string;
  upload: number;
  download: number;
  total: number;
  expire: number | null;
  updatedAt: number;
  warnings: string[];
  servers: Server[];
}
export interface CustomRule {
  id: string;
  kind: "domain" | "domain_suffix" | "ip_cidr";
  value: string;
  action: "direct" | "proxy" | "block";
}
export interface Routing {
  preset: "smart" | "blocked" | "global";
  blockAds: boolean;
  custom: CustomRule[];
  appMode: "off" | "include" | "exclude" | "rules";
  apps: Application[];
}
export interface Application {
  name: string;
  path: string;
  source: string;
  action?: "proxy" | "direct";
  icon?: string;
}
export interface Preferences {
  mode: "proxy" | "tun";
  autostart: boolean;
  closeToTray: boolean;
  reduceMotion: boolean;
  autoReconnect: boolean;
  autopilot: boolean;
  autoCheckUpdates: boolean;
  autoUpdate: boolean;
  soundProfile: "off" | "air" | "glass" | "digital" | "soft";
  accent: "teal" | "blue" | "violet" | "rose" | "amber" | "lime";
  routing: Routing;
}
export interface LogEntry {
  time: number;
  level: string;
  message: string;
}
export interface Snapshot {
  status:
    "disconnected" | "connecting" | "connected" | "disconnecting" | "error";
  selectedId: string | null;
  connectedAt: number | null;
  subscription: Subscription | null;
  preferences: Preferences;
  downloadSpeed: number;
  uploadSpeed: number;
  downloadTotal: number;
  uploadTotal: number;
  coreVersion: string;
  error: string | null;
  verified: boolean;
  connectionWarning: string | null;
  userLocation: UserLocation | null;
  fastestId: string | null;
  logs: LogEntry[];
}
export interface UserLocation {
  lat: number;
  lng: number;
  label: string;
  source: "device" | "ip";
  accuracyM: number | null;
  updatedAt: number;
}
