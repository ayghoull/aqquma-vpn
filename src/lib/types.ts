export interface Server {
  id: string;
  isAuto?: boolean;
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
  exitCheck?: { checkedAt: number; delayMs: number | null } | null;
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
  torrentDirect: boolean;
  allowLan?: boolean;
  tunStack: "system" | "gvisor";
  custom: CustomRule[];
  appMode: "off" | "include" | "exclude" | "rules";
  apps: Application[];
}
export interface Application {
  name: string;
  path: string;
  source: string;
  action?: "proxy" | "direct";
  matchByName?: boolean;
  icon?: string;
}
export interface Preferences {
  mode: ConnectionMode;
  autostart: boolean;
  startupToTray: boolean;
  connectOnAutostart: boolean;
  pingOnStartup: boolean;
  autoRefreshSubscription: boolean;
  closeToTray: boolean;
  reduceMotion: boolean;
  autoReconnect: boolean;
  autoCheckUpdates: boolean;
  autoUpdate: boolean;
  sendDiagnostics: boolean;
  recordConnections: boolean;
  favorites: string[];
  serverSort: "subscription" | "latency" | "location";
  soundProfile: "off" | "air" | "glass" | "digital" | "soft";
  accent: "teal" | "blue" | "violet" | "rose" | "amber" | "lime";
  routing: Routing;
}
export type ConnectionMode = "proxy" | "tun" | "proxy-only";
export interface NetworkReport {
  dns: { tag: string; kind: string; server: string; viaProxy: boolean }[];
  defaultDns: string;
  bootstrapDns: string;
  ipStrategy: string;
  defaultOutbound: string;
  routeRules: number;
  ruleSets: number;
  lanDirect: boolean;
}
export interface LocalProxy {
  address: string;
  username: string;
  password: string;
}
export interface LogEntry {
  time: number;
  level: string;
  message: string;
  connectionGeneration: number;
}
export interface ConnectionLogEntry {
  session: number;
  id: number;
  time: number;
  domain: string | null;
  destination?: string;
  port: number | null;
  path: string | null;
  transport: string | null;
  rule: number | null;
  error: string | null;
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
  connectionGeneration: number;
  logs: LogEntry[];
  network: NetworkReport | null;
  routingCatalogVersion: string;
}
export interface UserLocation {
  lat: number;
  lng: number;
  label: string;
  source: "fixed";
  accuracyM: number | null;
  updatedAt: number;
}
