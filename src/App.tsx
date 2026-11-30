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
  LogOut,
  Maximize2,
  Minus,
  Plus,
  Power,
  RefreshCw,
  Route,
  Search,
  Settings2,
  ShieldCheck,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  Trash2,
  Volume2,
  MapPin,
  Zap,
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
import { useLocation } from "./lib/useLocation";
import type { CustomRule, Preferences, Server, Snapshot } from "./lib/types";
import { accents, Dialog, Flag, Select, Toggle } from "./components/Controls";

import "./styles.css";
import UpdateSettings from "./components/UpdateSettings";
import { pingClass, pingDescription } from "./lib/ping";
import RoutingPanel from "./components/RoutingPanel";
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
const serverTitle = (s: Server) => countryNames[s.country] || s.name;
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
  fastest,
}: {
  servers: Server[];
  selected: string | null;
  busy: boolean;
  onSelect: (id: string) => void;
  fastest: string | null;
}) {
  return (
    <div className="server-list">
      {servers.map((s) => (
        <div
          className={`server-row ${selected === s.id ? "is-selected" : ""} ${fastest === s.id ? "is-fastest" : ""}`}
          key={s.id}
        >
          <button
            className="server-main"
            disabled={busy}
            aria-pressed={selected === s.id}
            onClick={() => onSelect(s.id)}
          >
            <Flag country={s.country} />
            <span className="server-info">
              <strong>
                {serverTitle(s)}
                {fastest === s.id && (
                  <span
                    className="fastest-mark"
                    title="Самый быстрый сервер"
                    aria-label="Самый быстрый сервер"
                  >
                    <Zap size={17} />
                  </span>
                )}
              </strong>
              <small className="server-city">{s.city}</small>
              <small
                className="server-protocol"
                title={s.protocol.replaceAll(" · ", " / ")}
              >
                {s.protocol.replaceAll(" · ", " / ")}
              </small>
              {s.load !== null && (
                <span className="server-load">
                  Нагрузка {s.load}%<i style={{ width: `${s.load}%` }} />
                </span>
              )}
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
                {s.ping === null ? "—" : s.ping}
                <small>{s.ping === null ? "" : " мс"}</small>
              </span>
            </span>
          </button>
          <span className="server-chevron" aria-hidden="true">
            <ChevronRight size={15} />
          </span>
        </div>
      ))}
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
  const [measuring, setMeasuring] = useState(false);
  const [admin, setAdmin] = useState(false);
  const [nativePreview, setNativePreview] = useState<boolean | null>(null);
  const { locating, refresh: refreshLocation } = useLocation(
    native && nativePreview === false,
    state,
    setState,
    notify,
  );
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
  const visibleServers = servers.filter((s) =>
    `${s.name} ${serverTitle(s)} ${s.city} ${s.protocol}`
      .toLowerCase()
      .includes(query.toLowerCase()),
  );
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
  async function connect(id?: string, mode?: "proxy" | "tun") {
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
      const snapshot = await call("import_subscription", { url: valid });
      setState(snapshot);
      setSelected(snapshot.selectedId);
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
  async function measure() {
    if (demo) {
      notify("В демонстрации пинг не измеряется.", false);
      return;
    }
    if (measuring) return;
    setMeasuring(true);
    try {
      setState(await call("measure_servers"));
    } catch (e) {
      notify(String(e));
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
                  onClick={measure}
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
              <button
                className="server-autopilot"
                role="checkbox"
                aria-label="Автопилот"
                aria-checked={state.preferences.autopilot}
                disabled={working}
                onClick={() =>
                  save({ autopilot: !state.preferences.autopilot })
                }
              >
                <span>
                  <Zap size={18} />
                  Автопилот
                </span>
                <span
                  className={`autopilot-check ${state.preferences.autopilot ? "checked" : ""}`}
                >
                  {state.preferences.autopilot && <Check size={15} />}
                </span>
              </button>
              <div className="server-scroll">
                {servers.length ? (
                  <>
                    <ServerList
                      servers={visibleServers}
                      selected={current?.id ?? null}
                      busy={working}
                      onSelect={select}
                      fastest={
                        state.preferences.autopilot ? state.fastestId : null
                      }
                    />
                    {!visibleServers.length && (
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
                <span>Desktop 0.6.0</span>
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
                          userLocation={state.userLocation}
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
                    <section className="content-page">
                      <div className="page-heading">
                        <h1>Журнал</h1>
                      </div>
                      <div className="console-heading">
                        <span>
                          <Terminal size={15} />
                          {state.coreVersion}
                        </span>
                        <button
                          className="text-button"
                          disabled={working}
                          onClick={() => run("clear_logs")}
                        >
                          <Trash2 size={13} />
                          Очистить
                        </button>
                      </div>
                      <div
                        className="console"
                        role="log"
                        aria-label="Журнал ядра"
                      >
                        {state.logs.length ? (
                          state.logs.map((l, i) => (
                            <div
                              className={`log-line log-${l.level}`}
                              key={`${l.time}-${i}`}
                            >
                              <time>
                                {new Date(l.time * 1000).toLocaleTimeString(
                                  "ru-RU",
                                )}
                              </time>
                              <span>{l.level.toUpperCase()}</span>
                              <code>{l.message}</code>
                            </div>
                          ))
                        ) : (
                          <div className="console-empty">
                            <Terminal size={25} />
                            <p>
                              События появятся при подключении.
                              <br />
                              Журнал хранится только в памяти.
                            </p>
                          </div>
                        )}
                      </div>
                    </section>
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
                              ]}
                            />
                          </div>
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
                          className="settings-section geo-setting"
                          data-settings-group="connection"
                        >
                          <h2>Моя точка</h2>
                          <div className="setting-row">
                            <div>
                              <strong>
                                {state.userLocation?.source === "device"
                                  ? "Геолокация устройства"
                                  : state.userLocation?.label ||
                                    "Местоположение не определено"}
                              </strong>
                              <p>
                                {state.userLocation?.source === "ip"
                                  ? "Приблизительно по IP, до подключения VPN"
                                  : state.userLocation?.accuracyM
                                    ? `Точность около ${Math.round(state.userLocation.accuracyM)} м`
                                    : "Используется геолокация Windows или адрес IP"}
                              </p>
                            </div>
                            <button
                              className="text-button"
                              aria-label="Определить местоположение"
                              disabled={locating}
                              onClick={() => refreshLocation(false)}
                            >
                              {locating ? (
                                <Loader2 className="spin" size={18} />
                              ) : (
                                <MapPin size={18} />
                              )}{" "}
                              {locating ? "Определяем…" : "Обновить"}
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
                                disabled={working}
                                on={state.preferences[s.key]}
                                onClick={() =>
                                  save({ [s.key]: !state.preferences[s.key] })
                                }
                              />
                            </div>
                          ))}
                        </section>
                        <div data-settings-group="updates">
                          <UpdateSettings state={state} save={save} />
                        </div>
                      </div>
                      <div className="about-line">
                        <Brand />
                        <span>
                          Desktop 0.6.0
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
                  <Flag country={current.country} />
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
                  aria-pressed={state.preferences.mode === "proxy"}
                  className={
                    state.preferences.mode === "proxy" ? "selected" : ""
                  }
                  disabled={working}
                  onClick={() => save({ mode: "proxy" })}
                >
                  Proxy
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
                    operationBusy ||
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

function TrayPanel() {
  const { state, busy, notice, setNotice, run } = useVPN();
  const servers = state.subscription?.servers ?? [];
  const selected = servers.find((s) => s.id === state.selectedId) || servers[0];
  const connected = state.status === "connected";
  useEffect(() => {
    document.documentElement.dataset.accent = state.preferences.accent;
  }, [state.preferences.accent]);
  return (
    <div className="tray-panel">
      <div className="tray-heading">
        <Brand />
        <button
          className="icon-button"
          aria-label="Открыть приложение"
          onClick={() => windowAction("show-main")}
        >
          <ArrowUpRight size={17} />
        </button>
      </div>
      <div className={`tray-state ${connected ? "online" : ""}`}>
        <span />
        {connected
          ? state.verified
            ? "Вы подключены"
            : "Доступ не подтверждён"
          : state.status === "connecting"
            ? "Подключение…"
            : "Не подключено"}
      </div>
      <div className="tray-servers">
        {servers.length ? (
          servers.slice(0, 10).map((s) => (
            <button
              key={s.id}
              disabled={busy}
              className={s.id === selected?.id ? "selected" : ""}
              onClick={() => run("connect_server", { id: s.id })}
            >
              <Flag country={s.country} />
              <span>
                {serverTitle(s)}
                <small>{s.protocol}</small>
              </span>
              {s.id === selected?.id && <Check size={14} />}
            </button>
          ))
        ) : (
          <p>Добавьте подписку в приложении.</p>
        )}
      </div>
      <div className="tray-actions">
        <button
          className="button button-white full"
          disabled={busy || !selected}
          onClick={() =>
            connected
              ? run("disconnect")
              : run("connect_server", { id: selected?.id })
          }
        >
          <Power size={15} />
          {connected ? "Отключиться" : "Подключиться"}
        </button>
        <button
          className="text-button muted"
          onClick={() => windowAction("quit")}
        >
          <LogOut size={13} />
          Выйти из AQQUMA
        </button>
      </div>
      {notice && (
        <button className="tray-error" onClick={() => setNotice(null)}>
          {notice.text}
        </button>
      )}
    </div>
  );
}
export default function App() {
  const tray = native
    ? getCurrentWindow().label === "tray-panel"
    : new URLSearchParams(location.search).get("view") === "tray";
  return tray ? <TrayPanel /> : <MainApp />;
}
