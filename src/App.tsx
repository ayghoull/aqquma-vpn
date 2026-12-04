import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, MotionConfig } from "framer-motion";
import {
  Activity,
  AppWindow,
  ArrowDownLeft,
  ArrowUpRight,
  ArrowRight,
  Check,
  ChevronRight,
  Globe2,
  House,
  Link2,
  Loader2,
  LockKeyhole,
  Maximize2,
  Minus,
  MoreHorizontal,
  Plus,
  Power,
  RefreshCw,
  Route,
  Search,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Star,
  Terminal,
  Trash2,
  Volume2,
  X,
} from "lucide-react";
import {
  bytes,
  call,
  checkSubscriptionURL,
  demoServers,
  duration,
  native,
} from "./lib/api";
import { useVPN } from "./lib/useVPN";
import type {
  ConnectionMode,
  CustomRule,
  Preferences,
  Server,
  Snapshot,
} from "./lib/types";
import { accents, Dialog, Select, Toggle } from "./components/Controls";

import "./styles.css";
import UpdateSettings from "./components/UpdateSettings";
import { pingClass, pingDescription } from "./lib/ping";
import RoutingPanel from "./components/RoutingPanel";
import TrayPanel from "./components/TrayPanel";
import JournalPanel from "./components/JournalPanel";
import LocalProxyDetails from "./components/LocalProxyDetails";
import { ServerIcon, autoServerTitle } from "./components/ServerIcon";
import { appVersion } from "./lib/version";
const Globe = lazy(() => import("./components/Globe"));
type Page = "home" | "routing" | "logs" | "settings";
const presets = [
  {
    id: "smart",
    title: "Умный",
    caption: "Свобода без лишних настроек",
    description:
      "Российские и локальные ресурсы напрямую. Остальное — через VPN.",
  },
  {
    id: "blocked",
    title: "Только выбранные",
    caption: "VPN для выбранных ресурсов",
    description:
      "Только ресурсы из списка AQQUMA через VPN. Остальное напрямую.",
  },
  {
    id: "global",
    title: "Всё через VPN",
    caption: "Весь интернет через VPN",
    description:
      "Весь интернет через выбранный сервер. Локальная сеть доступна напрямую.",
  },
] as const;
const countryNames: Record<string, string> = {
  FI: "Финляндия",
  DE: "Германия",
  NL: "Нидерланды",
  US: "США",
  JP: "Япония",
  FR: "Франция",
  SE: "Швеция",
};
const serverTitle = (s: Server) =>
  s.isAuto ? autoServerTitle(s.name) : countryNames[s.country] || s.name;
const navigation = [
  { page: "home" as const, label: "Главная", icon: House },
  { page: "routing" as const, label: "Маршрутизация", icon: Route },
  { page: "logs" as const, label: "Журнал", icon: Terminal },
  { page: "settings" as const, label: "Настройки", icon: Settings2 },
];

async function windowAction(action: string) {
  if (native) await call<void>("window_control", { action });
}
function Brand() {
  return (
    <div className="brand">
      <img src="./brand/mark.png" alt="Бабочка AQQUMA" />
      <span>
        AQQUMA<span className="brand-vpn">VPN</span>
      </span>
    </div>
  );
}
function Notice({
  notice,
  onClose,
}: {
  notice: { text: string; error: boolean } | null;
  onClose: () => void;
}) {
  return (
    <AnimatePresence>
      {notice && (
        <motion.div
          role={notice.error ? "alert" : "status"}
          className={`notice ${notice.error ? "notice-error" : ""}`}
          initial={{ opacity: 0, y: 12 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: 8 }}
        >
          {notice.error ? <Activity size={17} /> : <Check size={17} />}
          <span>{notice.text}</span>
          <button onClick={onClose} aria-label="Скрыть уведомление">
            <X size={15} />
          </button>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
function ServerList({
  servers,
  selected,
  busy,
  onSelect,
  favorites,
  measuring,
  onMeasure,
  onFavorite,
}: {
  servers: Server[];
  selected: string | null;
  busy: boolean;
  onSelect: (id: string) => void;
  favorites: Set<string>;
  measuring: boolean;
  onMeasure: (id: string) => void;
  onFavorite: (id: string) => void;
}) {
  const [menu, setMenu] = useState<string | null>(null);
  return (
    <div className="server-list">
      {servers.map((s) => {
        const favorite = favorites.has(s.id);
        const exit = s.exitCheck;
        const exitLabel =
          exit?.delayMs == null
            ? "HTTPS через VPN · выход не подтверждён"
            : `HTTPS через VPN · ${exit.delayMs} мс`;
        return (
          <div
            className={`server-row ${selected === s.id ? "is-selected" : ""}`}
            key={s.id}
          >
            <button
              className="server-main"
              disabled={busy}
              aria-pressed={selected === s.id}
              onClick={() => onSelect(s.id)}
            >
              <ServerIcon server={s} />
              <span className="server-info">
                <span
                  className="server-location"
                  title={[serverTitle(s), s.city].filter(Boolean).join(" · ")}
                >
                  <strong>{serverTitle(s)}</strong>
                  {favorite && (
                    <Star
                      className="server-favorite"
                      size={12}
                      aria-label="В избранном"
                    />
                  )}
                  {s.city && <small className="server-city">{s.city}</small>}
                  {exit && (
                    <span
                      className={`server-exit ${exit.delayMs === null ? "unavailable" : "reachable"}`}
                      title={exitLabel}
                      aria-label={exitLabel}
                    >
                      <ShieldCheck size={14} aria-hidden />
                      {exit.delayMs === null ? "n/a" : `${exit.delayMs} мс`}
                    </span>
                  )}
                </span>
                <span className="server-details">
                  <small
                    className="server-protocol"
                    title={s.protocol.replaceAll(" · ", " / ")}
                  >
                    {s.protocol.replaceAll(" · ", " / ")}
                  </small>
                  {s.load !== null && (
                    <small
                      className="server-capacity"
                      title={`Нагрузка ${s.load}%`}
                    >
                      {s.load}%
                    </small>
                  )}
                </span>
              </span>
              <span
                className={`ping ${pingClass(s)}`}
                title={pingDescription(s)}
                aria-label={pingDescription(s)}
              >
                <span className="signal">
                  <i />
                  <i />
                  <i />
                </span>
                <span>
                  {s.ping === null ? "n/a" : s.ping}
                  <small>{s.ping === null ? "" : " мс"}</small>
                </span>
              </span>
            </button>
            <div
              className="server-row-actions"
              onBlur={(event) => {
                if (!event.currentTarget.contains(event.relatedTarget))
                  setMenu(null);
              }}
              onKeyDown={(event) => {
                if (event.key === "Escape") setMenu(null);
              }}
            >
              <button
                type="button"
                className="icon-button"
                aria-label={`Действия · ${serverTitle(s)} · ${s.protocol}`}
                aria-expanded={menu === s.id}
                onClick={() => setMenu(menu === s.id ? null : s.id)}
              >
                <MoreHorizontal size={17} />
              </button>
              {menu === s.id && (
                <div className="server-action-menu">
                  <button
                    disabled={measuring || busy}
                    onClick={() => {
                      setMenu(null);
                      onMeasure(s.id);
                    }}
                  >
                    <Activity size={15} /> Проверить сервер
                  </button>
                  <button
                    disabled={busy}
                    onClick={() => {
                      setMenu(null);
                      onFavorite(s.id);
                    }}
                  >
                    <Star size={15} />{" "}
                    {favorite ? "Убрать из избранного" : "В избранное"}
                  </button>
                </div>
              )}
            </div>
          </div>
        );
      })}
    </div>
  );
}

function MainApp() {
  const {
    state,
    setState,
    busy,
    operationBusy,
    notice,
    setNotice,
    notify,
    run,
  } = useVPN();
  const [page, setPage] = useState<Page>("home");
  const [settingsTab, setSettingsTab] = useState("appearance");
  const [demo, setDemo] = useState(
    new URLSearchParams(location.search).get("demo") === "1",
  );
  const [focusPreview, setFocusPreview] = useState(false);
  const [localAccent, setLocalAccent] = useState<Preferences["accent"]>(
    () =>
      (!native
        ? (localStorage.getItem("aqquma-accent") as Preferences["accent"])
        : null) || "teal",
  );
  const [selected, setSelected] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [protocolFilter, setProtocolFilter] = useState("all");
  const [favoritesOnly, setFavoritesOnly] = useState(false);
  const [serversCollapsed, setServersCollapsed] = useState(false);
  const [measuring, setMeasuring] = useState(false);
  const [admin, setAdmin] = useState(false);
  const [nativePreview, setNativePreview] = useState<boolean | null>(null);
  const [modal, setModal] = useState<"subscription" | "forget" | "help" | null>(
    null,
  );
  const [url, setURL] = useState("");
  const [formError, setFormError] = useState("");
  const [importing, setImporting] = useState(false);
  const [clock, setClock] = useState(Date.now());
  const mainScroll = useRef<HTMLDivElement>(null);
  const search = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (native) {
      call<{ isAdmin: boolean; preview: boolean }>("environment")
        .then((e) => {
          setAdmin(e.isAdmin);
          setNativePreview(e.preview);
          if (e.preview) setDemo(true);
        })
        .catch(() => {});
    }
    const context = (e: Event) => e.preventDefault();
    document.addEventListener("contextmenu", context);
    const keyboard = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.focus();
      }
    };
    document.addEventListener("keydown", keyboard);
    return () => {
      document.removeEventListener("contextmenu", context);
      document.removeEventListener("keydown", keyboard);
    };
  }, []);
  useEffect(() => {
    if (state.selectedId) setSelected(state.selectedId);
  }, [state.selectedId]);
  useEffect(() => {
    mainScroll.current?.scrollTo({ top: 0, behavior: "instant" });
  }, [page]);
  useEffect(() => {
    if (state.status === "connected") setDemo(false);
    if (state.status !== "connected") return;
    const timer = setInterval(() => setClock(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [state.status]);
  const accentId = native ? state.preferences.accent : localAccent;
  const accent = accents.find((a) => a.id === accentId) || accents[0];
  useEffect(() => {
    document.documentElement.dataset.accent = accent.id;
  }, [accent.id]);
  const servers = demo ? demoServers : (state.subscription?.servers ?? []);
  const current =
    servers.find((s) => s.id === selected) ||
    servers.find((s) => s.id === state.selectedId) ||
    servers[0];
  const connected = state.status === "connected" && !demo;
  const connecting = state.status === "connecting" && !demo;
  const working = busy || importing;
  const phase = demo
    ? focusPreview
      ? "connected"
      : "idle"
    : connecting
      ? "connecting"
      : connected
        ? "connected"
        : "idle";
  const status = demo
    ? "Демонстрация · без VPN"
    : connected
      ? state.verified
        ? "Подключено"
        : "Запущено · без проверки"
      : connecting
        ? "Подключение…"
        : state.status === "disconnecting"
          ? "Отключение…"
          : state.status === "error"
            ? "Ошибка подключения"
            : "Не подключено";
  const favorites = new Set(state.preferences.favorites);
  const protocolKey = (s: Server) =>
    s.isAuto ? "Авто" : s.protocol.split(/\s/)[0];
  const visibleServers = servers
    .filter(
      (s) =>
        `${s.name} ${serverTitle(s)} ${s.city} ${s.protocol}`
          .toLowerCase()
          .includes(query.toLowerCase()) &&
        (!favoritesOnly || favorites.has(s.id)) &&
        (protocolFilter === "all" || protocolKey(s) === protocolFilter),
    )
    .sort((a, b) => {
      const pinned =
        Number(favorites.has(b.id)) - Number(favorites.has(a.id)) ||
        Number(!!b.isAuto) - Number(!!a.isAuto);
      if (pinned) return pinned;
      if (state.preferences.serverSort === "latency")
        return (a.ping ?? Infinity) - (b.ping ?? Infinity) || 0;
      if (state.preferences.serverSort === "location")
        return (
          serverTitle(a).localeCompare(serverTitle(b), "ru") ||
          a.city.localeCompare(b.city, "ru")
        );
      return 0;
    });
  const sub = state.subscription;
  const used = sub ? sub.download + sub.upload : 0;
  const remaining =
    sub && sub.total > 0
      ? bytes(Math.max(0, sub.total - used))
      : sub
        ? "Без лимита"
        : "Подписка не добавлена";
  const activePreset =
    presets.find((p) => p.id === state.preferences.routing.preset) ||
    presets[0];
  async function connect(id?: string, mode?: ConnectionMode) {
    if (demo) {
      setFocusPreview(true);
      notify("Демонстрация анимации. VPN не подключён.", false);
      return;
    }
    if (!sub) {
      setFormError("");
      setModal("subscription");
      return;
    }
    const target = id || current?.id;
    if (!target) return;
    if (mode && mode !== state.preferences.mode) {
      const result = await run("save_preferences", {
        preferences: { ...state.preferences, mode },
      });
      if (!result) return;
      if (result.status === "connected" && result.selectedId === target) return;
    }
    await run("connect_server", { id: target });
  }
  async function stop() {
    if (demo) {
      setFocusPreview(false);
      return;
    }
    await run("disconnect");
  }
  function select(id: string) {
    setSelected(id);
    if (connected && id !== state.selectedId) void connect(id);
  }
  async function save(patch: Partial<Preferences>, message?: string) {
    if (!native) {
      if (patch.accent) {
        setLocalAccent(patch.accent);
        localStorage.setItem("aqquma-accent", patch.accent);
      }
      setState((s) => ({ ...s, preferences: { ...s.preferences, ...patch } }));
      return;
    }
    return run(
      "save_preferences",
      { preferences: { ...state.preferences, ...patch } },
      message,
    );
  }
  async function importSubscription() {
    let valid: string;
    setFormError("");
    try {
      valid = checkSubscriptionURL(url);
    } catch (e) {
      setFormError((e as Error).message);
      return;
    }
    setImporting(true);
    try {
      const snapshot = await run("import_subscription", { url: valid });
      if (!snapshot) return;
      setDemo(false);
      setModal(null);
      setURL("");
      notify("Подписка обновлена", false);
    } catch (e) {
      setFormError(String(e));
    } finally {
      setImporting(false);
    }
  }
  async function measure(id?: string) {
    if (demo) {
      return;
    }
    if (measuring) return;
    setMeasuring(true);
    try {
      // Measurements arrive as ordered state events; ignore a potentially
      // delayed IPC snapshot from an older subscription/session.
      await call("measure_servers", { serverId: id ?? null, checkExit: !!id });
    } catch {
      setState((s) => ({
        ...s,
        subscription: s.subscription
          ? {
              ...s.subscription,
              servers: s.subscription.servers.map((server) =>
                id && server.id !== id
                  ? server
                  : {
                      ...server,
                      ping: null,
                      pingQuality: "bad",
                      pingUpdatedAt: Math.floor(Date.now() / 1000),
                    },
              ),
            }
          : null,
      }));
    } finally {
      setMeasuring(false);
    }
  }
  async function previewSound(connected: boolean) {
    const profile = state.preferences.soundProfile;
    if (profile === "off") return;
    try {
      if (native) await call<void>("preview_sound", { profile, connected });
      else
        await new Audio(
          `./audio/${profile}-${connected ? "connect" : "disconnect"}.wav`,
        ).play();
    } catch {
      notify("Не удалось воспроизвести звук");
    }
  }
  async function updateRouting() {
    if (demo) {
      notify("Обновление правил доступно в приложении.", false);
      return;
    }
    await run<string>("update_routing", undefined, "Маршрутизация обновлена");
  }
  async function preset(id: Preferences["routing"]["preset"]) {
    await save({ routing: { ...state.preferences.routing, preset: id } });
  }
  const seconds =
    connected && state.connectedAt
      ? Math.floor(clock / 1000) - state.connectedAt
      : 0;
  return (
    <MotionConfig
      reducedMotion={state.preferences.reduceMotion ? "always" : "user"}
    >
      <div className="window-root">
        <header
          className="titlebar"
          onMouseDown={(e) => {
            if (
              e.button === 0 &&
              !(e.target as HTMLElement).closest("button,input,a")
            )
              void windowAction("drag");
          }}
          onDoubleClick={(e) => {
            if (!(e.target as HTMLElement).closest("button"))
              void windowAction("maximize");
          }}
        >
          <Brand />
          <nav className="top-navigation" aria-label="Разделы">
            {navigation.map((n) => (
              <button
                key={n.page}
                className={page === n.page ? "active" : ""}
                aria-label={n.label}
                aria-pressed={page === n.page}
                onClick={() => setPage(n.page)}
              >
                <n.icon size={20} />
                <span>{n.label}</span>
              </button>
            ))}
          </nav>
          <div className="titlebar-right">
            {demo && (
              <button
                className="demo-chip"
                onClick={() => {
                  setDemo(false);
                  setFocusPreview(false);
                }}
              >
                Демонстрация <X size={11} />
              </button>
            )}
            <span className={`header-status ${connected ? "online" : ""}`}>
              <i />
              {connected ? (state.verified ? "В сети" : "Запущено") : "AQQUMA"}
            </span>
            <div className="window-buttons">
              <button
                aria-label="Свернуть"
                onClick={() => windowAction("minimize")}
              >
                <Minus size={16} />
              </button>
              <button
                aria-label="Развернуть"
                onClick={() => windowAction("maximize")}
              >
                <Maximize2 size={12} />
              </button>
              <button
                className="window-close"
                aria-label="Закрыть окно"
                onClick={() => windowAction("close")}
              >
                <X size={16} />
              </button>
            </div>
          </div>
        </header>
        <div className="workspace">
          {page === "home" && (
            <aside className="server-pane">
              <div className="server-heading">
                <h2>
                  Серверы
                  <span>{servers.length.toString().padStart(2, "0")}</span>
                </h2>
                <div>
                  <button
                    className="icon-button"
                    aria-label="Добавить подписку"
                    onClick={() => {
                      setModal("subscription");
                      setFormError("");
                    }}
                  >
                    <Plus size={20} />
                  </button>
                </div>
              </div>
              <label className="server-search">
                <Search size={14} />
                <input
                  ref={search}
                  aria-label="Поиск серверов"
                  placeholder="Найти локацию"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                />
                <kbd>⌃ K</kbd>
              </label>
              <div className="server-toolbar">
                <button
                  className="server-tool"
                  aria-label="Измерить пинг"
                  disabled={!servers.length || measuring || working}
                  onClick={() => measure()}
                >
                  <Activity size={16} className={measuring ? "pulse" : ""} />
                  <span>{measuring ? "Измеряем…" : "Пинг"}</span>
                </button>
                <button
                  className="server-tool"
                  aria-label="Обновить подписку"
                  disabled={!sub || working}
                  onClick={() =>
                    run("refresh_subscription", undefined, "Подписка обновлена")
                  }
                >
                  <RefreshCw size={15} />
                  <span>Обновить</span>
                </button>
              </div>
              {servers.length > 0 && (
                <div className="server-filters">
                  <Select
                    label="Протоколы серверов"
                    value={protocolFilter}
                    onChange={(value) => {
                      setProtocolFilter(value);
                      setServersCollapsed(false);
                    }}
                    options={[
                      { value: "all", label: "Все протоколы" },
                      ...Array.from(new Set(servers.map(protocolKey))).map(
                        (value) => ({ value, label: value }),
                      ),
                    ]}
                  />
                  <Select
                    label="Сортировка серверов"
                    value={state.preferences.serverSort}
                    onChange={(serverSort) => save({ serverSort })}
                    options={[
                      { value: "subscription", label: "По подписке" },
                      { value: "latency", label: "По пингу" },
                      { value: "location", label: "По стране" },
                    ]}
                  />
                  <button
                    type="button"
                    className="icon-button"
                    aria-label="Только избранные"
                    aria-pressed={favoritesOnly}
                    onClick={() => {
                      setFavoritesOnly(!favoritesOnly);
                      setServersCollapsed(false);
                    }}
                  >
                    <Star size={17} />
                  </button>
                </div>
              )}
              <div className="server-scroll">
                {servers.length ? (
                  <>
                    {sub && (
                      <button
                        type="button"
                        className="server-group"
                        aria-expanded={!serversCollapsed}
                        onClick={() => setServersCollapsed(!serversCollapsed)}
                      >
                        <ChevronRight size={14} />{" "}
                        <span>{sub.title || "AQQUMA VPN"}</span>
                        <small>{visibleServers.length}</small>
                      </button>
                    )}
                    {!serversCollapsed && (
                      <ServerList
                        servers={visibleServers}
                        selected={current?.id ?? null}
                        busy={working}
                        onSelect={select}
                        favorites={favorites}
                        measuring={measuring}
                        onMeasure={measure}
                        onFavorite={(id) =>
                          save({
                            favorites: favorites.has(id)
                              ? [...favorites].filter((value) => value !== id)
                              : [...favorites, id],
                          })
                        }
                      />
                    )}
                    {!serversCollapsed && !visibleServers.length && (
                      <p className="empty-hint">Ничего не найдено</p>
                    )}
                  </>
                ) : (
                  <div className="empty-servers">
                    <Globe2 size={26} />
                    <strong>Откройте свой мир</strong>
                    <p>
                      Локации появятся после
                      <br />
                      добавления подписки.
                    </p>
                    <button
                      className="text-button"
                      onClick={() => setDemo(true)}
                    >
                      Посмотреть интерфейс <ArrowRight size={13} />
                    </button>
                  </div>
                )}
              </div>
              <button
                className="access-card"
                onClick={() => {
                  setModal("subscription");
                  setFormError("");
                }}
              >
                <span className="access-symbol">
                  <ShieldCheck size={18} />
                </span>
                <span>
                  <strong>{sub ? "Мой доступ" : "Подключить AQQUMA"}</strong>
                  <small>{sub ? remaining : "Добавить вашу подписку"}</small>
                </span>
                <ChevronRight size={15} />
              </button>
              <div className="sidebar-footer">
                <button onClick={() => setModal("help")}>Помощь</button>
                <span>Desktop {appVersion}</span>
              </div>
            </aside>
          )}
          <main className={`main-pane page-${page}`}>
            <div className="ambient-background" />
            <div className="main-scroll" ref={mainScroll}>
              <AnimatePresence mode="wait">
                <motion.div
                  key={page}
                  onAnimationStart={() => {
                    mainScroll.current?.scrollTo({
                      top: 0,
                      behavior: "instant",
                    });
                  }}
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -5 }}
                  transition={{ duration: 0.18 }}
                >
                  {page === "home" && (
                    <section className="world-stage">
                      <div className="world-toolbar">
                        <Select
                          label="Сценарий маршрутизации"
                          value={state.preferences.routing.preset}
                          onChange={preset}
                          options={presets.map((p) => ({
                            value: p.id,
                            label: p.title,
                          }))}
                        />
                      </div>
                      <Suspense
                        fallback={
                          <div className="globe-placeholder">
                            <Loader2 className="spin" size={32} />
                          </div>
                        }
                      >
                        <Globe
                          sessionKey={state.connectionGeneration}
                          servers={servers}
                          selected={current?.id ?? null}
                          phase={phase}
                          accent={accent.color}
                          reduced={state.preferences.reduceMotion}
                        />
                      </Suspense>
                      <div className="world-summary">
                        <h1 className={connected ? "online" : ""}>
                          {demo
                            ? focusPreview
                              ? "Обзор локации"
                              : "Не подключено"
                            : status}
                        </h1>
                        <p>
                          {current
                            ? serverTitle(current) + " · " + current.city
                            : "Выберите сервер"}
                          {connected && current?.ping !== null
                            ? " · " + current?.ping + " мс"
                            : ""}
                        </p>
                        <div className="world-metrics">
                          <span className="mono">{duration(seconds)}</span>
                          <span>
                            <ArrowDownLeft size={20} />
                            {bytes(state.downloadSpeed)}/с
                          </span>
                          <span>
                            <ArrowUpRight size={20} />
                            {bytes(state.uploadSpeed)}/с
                          </span>
                        </div>
                      </div>
                      {state.error && !demo && (
                        <div
                          className="world-alert connection-error"
                          role="alert"
                        >
                          <span>{state.error}</span>
                          <button onClick={() => setPage("logs")}>
                            Журнал <ChevronRight size={18} />
                          </button>
                        </div>
                      )}
                      {state.connectionWarning && !demo && (
                        <div
                          className="world-alert connection-warning"
                          role="status"
                        >
                          {state.connectionWarning}
                        </div>
                      )}
                    </section>
                  )}
                  {page === "routing" && (
                    <RoutingPanel
                      routing={state.preferences.routing}
                      mode={state.preferences.mode}
                      network={state.network}
                      catalogVersion={state.routingCatalogVersion}
                      busy={working}
                      onApply={(routing, mode) =>
                        save(
                          { routing, ...(mode ? { mode } : {}) },
                          "Правила применены",
                        )
                      }
                      onUpdate={updateRouting}
                    />
                  )}
                  {page === "logs" && (
                    <JournalPanel
                      state={state}
                      busy={working}
                      onClear={() => run("clear_logs")}
                      onRecord={() =>
                        save({
                          recordConnections:
                            !state.preferences.recordConnections,
                        })
                      }
                      onSend={() =>
                        run<void>(
                          "send_connection_report",
                          undefined,
                          "Журнал принят сервером",
                        )
                      }
                      canSend={native && nativePreview === false}
                    />
                  )}
                  {page === "settings" && (
                    <section className="content-page settings-page">
                      <div className="page-heading">
                        <h1>Настройки</h1>
                      </div>
                      <div
                        className="settings-tabs"
                        role="tablist"
                        aria-label="Разделы настроек"
                        aria-orientation="vertical"
                      >
                        {[
                          {
                            id: "appearance",
                            label: "Оформление",
                            icon: Sparkles,
                          },
                          {
                            id: "connection",
                            label: "Подключение",
                            icon: ShieldCheck,
                          },
                          { id: "sounds", label: "Звуки", icon: Volume2 },
                          {
                            id: "application",
                            label: "Приложение",
                            icon: AppWindow,
                          },
                          {
                            id: "updates",
                            label: "Обновления",
                            icon: RefreshCw,
                          },
                        ].map((tab, index, tabs) => (
                          <button
                            key={tab.id}
                            id={`settings-tab-${tab.id}`}
                            role="tab"
                            aria-selected={settingsTab === tab.id}
                            aria-controls="settings-panel"
                            tabIndex={settingsTab === tab.id ? 0 : -1}
                            onClick={() => setSettingsTab(tab.id)}
                            onKeyDown={(event) => {
                              const step =
                                event.key === "ArrowRight" ||
                                event.key === "ArrowDown"
                                  ? 1
                                  : event.key === "ArrowLeft" ||
                                      event.key === "ArrowUp"
                                    ? -1
                                    : 0;
                              const target =
                                event.key === "Home"
                                  ? 0
                                  : event.key === "End"
                                    ? tabs.length - 1
                                    : step
                                      ? (index + step + tabs.length) %
                                        tabs.length
                                      : null;
                              if (target !== null) {
                                event.preventDefault();
                                setSettingsTab(tabs[target].id);
                                document
                                  .getElementById(
                                    `settings-tab-${tabs[target].id}`,
                                  )
                                  ?.focus();
                              }
                            }}
                          >
                            <tab.icon size={18} />
                            {tab.label}
                          </button>
                        ))}
                      </div>
                      <div
                        id="settings-panel"
                        role="tabpanel"
                        aria-labelledby={`settings-tab-${settingsTab}`}
                        className="settings-panel"
                        data-settings-tab={settingsTab}
                      >
                        <section
                          className="settings-section"
                          data-settings-group="appearance"
                        >
                          <div className="section-heading">
                            <h2>Цветовой акцент</h2>
                            <span>{accent.name}</span>
                          </div>
                          <div className="accent-swatches">
                            {accents.map((a) => (
                              <button
                                key={a.id}
                                aria-label={a.name}
                                aria-pressed={accent.id === a.id}
                                disabled={working}
                                style={
                                  { "--swatch": a.color } as React.CSSProperties
                                }
                                className={accent.id === a.id ? "selected" : ""}
                                onClick={() => save({ accent: a.id })}
                              >
                                <span>
                                  {accent.id === a.id && <Check size={16} />}
                                </span>
                                <small>{a.name}</small>
                              </button>
                            ))}
                          </div>
                          <div className="setting-row">
                            <div>
                              <strong>Меньше движения</strong>
                              <p>
                                Замедлить вращение и снизить частоту анимации.
                              </p>
                            </div>
                            <Toggle
                              label="Меньше движения"
                              disabled={working}
                              on={state.preferences.reduceMotion}
                              onClick={() =>
                                save({
                                  reduceMotion: !state.preferences.reduceMotion,
                                })
                              }
                            />
                          </div>
                        </section>
                        <section
                          className="settings-section"
                          data-settings-group="connection"
                        >
                          <h2>Подключение</h2>
                          <div className="setting-row">
                            <div>
                              <strong>Системный режим</strong>
                              <p>
                                Прокси для совместимых приложений или TUN для
                                всего компьютера.
                              </p>
                            </div>
                            <Select
                              label="Системный режим"
                              value={state.preferences.mode}
                              onChange={(mode) => save({ mode })}
                              options={[
                                { value: "proxy", label: "Системный прокси" },
                                { value: "tun", label: "TUN-туннель" },
                                { value: "proxy-only", label: "Только прокси" },
                              ]}
                            />
                          </div>
                          {state.preferences.mode === "proxy-only" && (
                            <LocalProxyDetails
                              key={`${state.connectionGeneration}-${connected}`}
                              connected={connected}
                              busy={working}
                            />
                          )}
                          {state.preferences.mode === "tun" && (
                            <div className="setting-row">
                              <div>
                                <strong>Стек TUN</strong>
                                <p>
                                  Совместимый стек помогает при сбросах
                                  соединения в Windows.
                                </p>
                              </div>
                              <Select
                                label="Стек TUN"
                                value={
                                  state.preferences.routing.tunStack || "system"
                                }
                                onChange={(tunStack) =>
                                  save({
                                    routing: {
                                      ...state.preferences.routing,
                                      tunStack,
                                    },
                                  })
                                }
                                options={[
                                  { value: "system", label: "Системный" },
                                  {
                                    value: "gvisor",
                                    label: "Совместимый (gVisor)",
                                  },
                                ]}
                              />
                            </div>
                          )}
                          {state.preferences.mode === "tun" && !admin && (
                            <div className="permission-note">
                              <ShieldCheck size={17} />
                              <div>
                                <strong>
                                  Для TUN нужны права администратора
                                </strong>
                                <p>
                                  Перезапуск вызовет стандартный запрос Windows.
                                </p>
                                <button
                                  className="text-button"
                                  disabled={working}
                                  onClick={() => run<void>("restart_as_admin")}
                                >
                                  Перезапустить с повышением прав{" "}
                                  <ArrowRight size={13} />
                                </button>
                              </div>
                            </div>
                          )}
                          <div className="setting-row">
                            <div>
                              <strong>Восстанавливать соединение</strong>
                              <p>После сна и сбоя ядра. До трёх попыток.</p>
                            </div>
                            <Toggle
                              label="Восстанавливать соединение"
                              disabled={working}
                              on={state.preferences.autoReconnect}
                              onClick={() =>
                                save({
                                  autoReconnect:
                                    !state.preferences.autoReconnect,
                                })
                              }
                            />
                          </div>
                        </section>
                        <section
                          className="settings-section"
                          data-settings-group="sounds"
                        >
                          <h2>Звуки</h2>
                          <div className="setting-row sound-row">
                            <strong>Подключение и отключение</strong>
                            <Select
                              label="Стиль звука"
                              value={state.preferences.soundProfile}
                              onChange={(soundProfile) =>
                                save({ soundProfile })
                              }
                              options={[
                                { value: "air", label: "Воздух" },
                                { value: "glass", label: "Стекло" },
                                { value: "digital", label: "Цифровой" },
                                { value: "soft", label: "Мягкий" },
                                { value: "off", label: "Без звука" },
                              ]}
                            />
                          </div>
                          <div className="sound-previews">
                            <button
                              className="button button-subtle"
                              disabled={
                                state.preferences.soundProfile === "off"
                              }
                              onClick={() => previewSound(true)}
                            >
                              <Volume2 size={18} />
                              Подключение
                            </button>
                            <button
                              className="button button-subtle"
                              disabled={
                                state.preferences.soundProfile === "off"
                              }
                              onClick={() => previewSound(false)}
                            >
                              <Volume2 size={18} />
                              Отключение
                            </button>
                          </div>
                        </section>

                        <section
                          className="settings-section"
                          data-settings-group="application"
                        >
                          <h2>Приложение</h2>
                          {[
                            {
                              key: "autostart" as const,
                              title: "Вместе с Windows",
                              caption:
                                "Запускать приложение при входе в систему.",
                            },
                            {
                              key: "startupToTray" as const,
                              title: "Скрывать окно при автозапуске",
                              caption:
                                "Запускать AQQUMA в трее при входе в Windows.",
                            },
                            {
                              key: "connectOnAutostart" as const,
                              title: "Подключаться при автозапуске",
                              caption:
                                "Использовать последнюю локацию, к которой удалось подключиться.",
                            },
                            {
                              key: "pingOnStartup" as const,
                              title: "Проверять пинг при запуске",
                              caption:
                                "Обновлять задержку всех локаций после открытия AQQUMA.",
                            },
                            {
                              key: "autoRefreshSubscription" as const,
                              title: "Обновлять подписку автоматически",
                              caption: "При запуске и затем раз в час.",
                            },
                            {
                              key: "closeToTray" as const,
                              title: "Сворачивать в трей",
                              caption: "Продолжать работу после закрытия окна.",
                            },
                          ].map((s) => (
                            <div className="setting-row" key={s.key}>
                              <div>
                                <strong>{s.title}</strong>
                                <p>{s.caption}</p>
                              </div>
                              <Toggle
                                label={s.title}
                                disabled={
                                  working ||
                                  ((s.key === "startupToTray" ||
                                    s.key === "connectOnAutostart") &&
                                    !state.preferences.autostart)
                                }
                                on={state.preferences[s.key]}
                                onClick={() =>
                                  save({ [s.key]: !state.preferences[s.key] })
                                }
                              />
                            </div>
                          ))}
                          <div className="setting-row">
                            <div>
                              <strong>Отправлять отчёты о сбоях</strong>
                              <p>
                                Версии, режим VPN и коды ошибок отправляются в
                                закрытый журнал AQQUMA. Для отправки нужна
                                действующая подписка. Адреса, ссылки и ключи в
                                отчёт не входят.
                              </p>
                            </div>
                            <Toggle
                              label="Отправлять отчёты о сбоях"
                              disabled={
                                working || !native || nativePreview !== false
                              }
                              on={state.preferences.sendDiagnostics}
                              onClick={() =>
                                run("set_diagnostics_enabled", {
                                  enabled: !state.preferences.sendDiagnostics,
                                })
                              }
                            />
                          </div>
                          {state.preferences.sendDiagnostics && (
                            <button
                              className="button button-subtle"
                              disabled={
                                working || !native || nativePreview !== false
                              }
                              onClick={() =>
                                run<void>(
                                  "send_diagnostics",
                                  undefined,
                                  "Отчёт принят сервером",
                                )
                              }
                            >
                              Отправить отчёт сейчас
                            </button>
                          )}
                        </section>
                        <div data-settings-group="updates">
                          <UpdateSettings state={state} save={save} />
                        </div>
                      </div>
                      <div className="about-line">
                        <Brand />
                        <span>
                          Desktop {appVersion}
                          <br />
                          sing-box 1.14.6 · Xray 26.11.9
                        </span>
                        <button
                          className="text-button"
                          onClick={() => setModal("help")}
                        >
                          О приложении <ChevronRight size={13} />
                        </button>
                      </div>
                    </section>
                  )}
                </motion.div>
              </AnimatePresence>
            </div>
            <div className="control-dock">
              <div className="dock-server">
                {current ? (
                  <ServerIcon server={current} />
                ) : (
                  <img src="./brand/mark.png" alt="" />
                )}
                <span>
                  <strong>
                    {current ? `${serverTitle(current)}` : "AQQUMA VPN"}
                  </strong>
                  <small className={connected ? "online" : ""}>{status}</small>
                </span>
              </div>
              <div className="mode-switch" aria-label="Режим подключения">
                <button
                  aria-label="Выбрать системный прокси"
                  aria-pressed={state.preferences.mode !== "tun"}
                  className={state.preferences.mode !== "tun" ? "selected" : ""}
                  disabled={working}
                  onClick={() => save({ mode: "proxy" })}
                >
                  {state.preferences.mode === "proxy-only" ? "Local" : "Proxy"}
                </button>
                <button
                  aria-label="Выбрать TUN"
                  aria-pressed={state.preferences.mode === "tun"}
                  className={state.preferences.mode === "tun" ? "selected" : ""}
                  disabled={working}
                  onClick={() => save({ mode: "tun" })}
                >
                  TUN
                </button>
              </div>
              <div className="dock-right">
                <span className="dock-timer mono">{duration(seconds)}</span>
                <button
                  className={`dock-power ${connected || (demo && focusPreview) ? "connected" : ""}`}
                  aria-label={
                    connected
                      ? "Отключить VPN"
                      : connecting
                        ? "Отменить подключение"
                        : demo && focusPreview
                          ? "Сбросить анимацию"
                          : "Подключить VPN"
                  }
                  disabled={
                    (operationBusy && !connecting) ||
                    importing ||
                    state.status === "disconnecting"
                  }
                  onClick={() =>
                    connected || connecting || (demo && focusPreview)
                      ? stop()
                      : connect()
                  }
                >
                  {working ? (
                    <Loader2 size={21} className="spin" />
                  ) : (
                    <Power size={18} />
                  )}
                  <span>
                    {working
                      ? "Подключаем…"
                      : connected
                        ? "Отключиться"
                        : connecting
                          ? "Отменить"
                          : demo && focusPreview
                            ? "Вернуть обзор"
                            : "Подключиться"}
                  </span>
                </button>
              </div>
            </div>
          </main>
        </div>
        {modal === "subscription" && (
          <Dialog
            title={sub ? "Ваш доступ к AQQUMA" : "Добро пожаловать."}
            onClose={() => {
              if (!importing) {
                setModal(null);
                setURL("");
              }
            }}
          >
            {sub && (
              <div className="subscription-summary">
                <span>
                  <ShieldCheck size={20} />
                  <strong>{remaining}</strong>
                </span>
                <p>
                  {bytes(used)} использовано
                  {sub.expire
                    ? ` · до ${new Date(sub.expire * 1000).toLocaleDateString("ru-RU")}`
                    : ""}
                </p>
                <div className="subscription-meter">
                  <i
                    style={{
                      width: `${sub.total ? Math.min(100, (used / sub.total) * 100) : 0}%`,
                    }}
                  />
                </div>
                <div className="subscription-actions">
                  <button
                    className="text-button"
                    disabled={working}
                    onClick={() =>
                      run(
                        "refresh_subscription",
                        undefined,
                        "Подписка обновлена",
                      )
                    }
                  >
                    <RefreshCw size={13} />
                    Обновить
                  </button>
                  <button
                    className="text-button danger"
                    onClick={() => setModal("forget")}
                  >
                    <Trash2 size={13} />
                    Удалить
                  </button>
                </div>
                {!!sub.warnings.length && (
                  <details className="profile-warnings">
                    <summary>Пропущено профилей: {sub.warnings.length}</summary>
                    {sub.warnings.map((w, i) => (
                      <p key={i}>{w}</p>
                    ))}
                  </details>
                )}
              </div>
            )}
            <form
              className="subscription-form"
              onSubmit={(e) => {
                e.preventDefault();
                void importSubscription();
              }}
            >
              <p>Ссылка из личного кабинета или бота AQQUMA VPN.</p>
              <label htmlFor="subscription-url">
                {sub ? "Заменить подписку" : "Ваша подписка"}
              </label>
              <div className="subscription-input">
                <Link2 size={16} />
                <input
                  id="subscription-url"
                  type="password"
                  autoComplete="off"
                  autoFocus={!sub}
                  spellCheck={false}
                  placeholder="https://sub.aqquma.online/…"
                  value={url}
                  onChange={(e) => {
                    setURL(e.target.value);
                    setFormError("");
                  }}
                />
              </div>
              {formError && (
                <p className="form-error" role="alert">
                  {formError}
                </p>
              )}
              <div className="privacy-note">
                <LockKeyhole size={12} />
                <span>
                  Только официальный домен. Ссылка и ключи защищены на вашем
                  компьютере.
                </span>
              </div>
              <button
                className="button button-white full"
                type="submit"
                disabled={importing || !url.trim()}
              >
                {importing ? (
                  <Loader2 className="spin" size={16} />
                ) : (
                  <Plus size={16} />
                )}
                Добавить подписку
              </button>
            </form>
          </Dialog>
        )}
        {modal === "forget" && (
          <Dialog title="Удалить подписку?" onClose={() => setModal(null)}>
            <div className="dialog-copy">
              <p>
                VPN отключится, а ссылка и ключи будут удалены из клиента.
                Подписку можно добавить снова.
              </p>
              <button
                className="button button-danger full"
                disabled={working}
                onClick={async () => {
                  const result = await run("forget_subscription");
                  if (result) setModal(null);
                }}
              >
                Удалить подписку
              </button>
            </div>
          </Dialog>
        )}
        {modal === "help" && (
          <Dialog title="Рядом, когда нужно." onClose={() => setModal(null)}>
            <div className="dialog-copy">
              <p>
                Скопируйте личную ссылку в кабинете{" "}
                <strong>aqquma.online</strong> или боте{" "}
                <strong>@aqqumavpn_bot</strong>, добавьте её и выберите сервер.
              </p>
              <p>
                Proxy действует на приложения, соблюдающие настройки Windows.
                TUN охватывает трафик компьютера и требует прав администратора.
              </p>
              <p>
                Глобус вращается автоматически. При подключении камера плавно
                приближается к стране. Масштабирование и перетаскивание
                отключены.
              </p>
              <button
                className="button button-subtle full"
                onClick={() => {
                  setDemo(true);
                  setFocusPreview(false);
                  setPage("home");
                  setModal(null);
                }}
                disabled={connected}
              >
                <Sparkles size={15} />
                Посмотреть демонстрацию
              </button>
              <small>
                Клиент не содержит kill switch. Логотип AQQUMA сохранён.
              </small>
            </div>
          </Dialog>
        )}
        <Notice notice={notice} onClose={() => setNotice(null)} />
      </div>
    </MotionConfig>
  );
}

export default function App() {
  const tray = native
    ? getCurrentWindow().label === "tray-panel"
    : new URLSearchParams(location.search).get("view") === "tray";
  return tray ? <TrayPanel serverTitle={serverTitle} /> : <MainApp />;
}
