import { useEffect, useRef, useState } from "react";
import {
  ArrowUpRight,
  Check,
  LoaderCircle,
  LogOut,
  Power,
  Shield,
  ShieldAlert,
  ShieldCheck,
  X,
} from "lucide-react";
import { call, native } from "../lib/api";
import { pingClass, pingDescription } from "../lib/ping";
import type { Server } from "../lib/types";
import { useVPN } from "../lib/useVPN";
import { autoServerTitle, ServerIcon } from "./ServerIcon";

export default function TrayPanel({
  serverTitle,
}: {
  serverTitle: (server: Server) => string;
}) {
  const { state, operationBusy, notice, setNotice, notify, run } = useVPN();
  const [choice, setChoice] = useState<{
    id: string;
    selectedId: string | null;
  }>();
  const profileList = useRef<HTMLUListElement>(null);
  const servers = state.subscription?.servers ?? [];
  const active = servers.find((server) => server.id === state.selectedId);
  const listed = active
    ? [active, ...servers.filter((server) => server.id !== active.id)]
    : servers;
  const chosen =
    choice?.selectedId === state.selectedId
      ? servers.find((server) => server.id === choice.id)
      : undefined;
  const selected = chosen ?? active ?? servers[0];
  const title = (server: Server) =>
    server.isAuto ? autoServerTitle(server.name) : serverTitle(server);
  const locationKey = (server: Server) =>
    JSON.stringify([title(server), server.city, server.protocol]);
  const locationCounts = new Map<string, number>();
  for (const server of listed) {
    if (server.isAuto) continue;
    const key = locationKey(server);
    locationCounts.set(key, (locationCounts.get(key) ?? 0) + 1);
  }
  const connected = state.status === "connected";
  const connecting = state.status === "connecting";
  const disconnecting = state.status === "disconnecting";
  const changing = connecting || disconnecting;
  const switching = connected && !!chosen && chosen.id !== state.selectedId;
  const warning = state.status === "error" || (connected && !state.verified);
  const online = connected && state.verified;
  const StatusIcon = changing
    ? LoaderCircle
    : warning
      ? ShieldAlert
      : online
        ? ShieldCheck
        : Shield;
  const statusText = {
    connected: state.verified ? "Подключено" : "Доступ не подтверждён",
    connecting: "Подключение…",
    disconnected: "Не подключено",
    disconnecting: "Отключение…",
    error: "Ошибка подключения",
  }[state.status];
  const actionText = connecting
    ? "Отменить подключение"
    : disconnecting
      ? "Отключение…"
      : switching
        ? "Сменить сервер"
        : connected
          ? "Отключиться"
          : "Подключиться";

  useEffect(() => {
    document.documentElement.dataset.accent = state.preferences.accent;
  }, [state.preferences.accent]);

  useEffect(() => {
    profileList.current?.scrollTo({ top: 0 });
  }, [active?.id]);

  useEffect(() => {
    const hide = (event: KeyboardEvent) => {
      if (event.key === "Escape" && native) {
        event.preventDefault();
        void call<void>("window_control", { action: "hide-tray" }).catch(
          (error) => notify(String(error)),
        );
      }
    };
    window.addEventListener("keydown", hide);
    return () => window.removeEventListener("keydown", hide);
  }, [notify]);

  const connect = () => {
    if (connecting || (connected && !switching)) {
      void run("disconnect");
    } else if (selected) {
      setChoice(undefined);
      void run("connect_server", { id: selected.id });
    }
  };
  const windowAction = (action: "show-main" | "quit") => {
    if (native) {
      void call<void>("window_control", { action }).catch((error) =>
        notify(String(error)),
      );
    } else if (action === "show-main") {
      window.location.assign("./");
    }
  };

  return (
    <main
      className="tray-popup"
      data-reduced-motion={state.preferences.reduceMotion || undefined}
    >
      <header className="tray-popup-header">
        <img src="./brand/mark.png" alt="" width="24" height="24" />
        <strong>
          AQQUMA <span>VPN</span>
        </strong>
        <span className="tray-popup-mode">
          {state.preferences.mode === "tun"
            ? "TUN"
            : state.preferences.mode === "proxy-only"
              ? "Local"
              : "Proxy"}
        </span>
      </header>

      <div
        className="tray-popup-status"
        data-tone={warning ? "warning" : online || changing ? "accent" : "idle"}
        role="status"
      >
        <span className="tray-popup-status-icon">
          <StatusIcon
            size={20}
            className={changing ? "tray-popup-spinner" : undefined}
            aria-hidden="true"
          />
        </span>
        <div>
          <strong>{statusText}</strong>
          {(connected || changing) && active && (
            <small>{active.isAuto ? title(active) : active.name}</small>
          )}
        </div>
      </div>

      <section
        className="tray-popup-profiles"
        aria-labelledby="tray-profiles-title"
      >
        <header>
          <h2 id="tray-profiles-title">Серверы</h2>
          {servers.length > 0 && <span>{servers.length}</span>}
        </header>
        {servers.length > 0 ? (
          <ul ref={profileList}>
            {listed.map((server) => {
              const label =
                (locationCounts.get(locationKey(server)) ?? 0) > 1
                  ? server.name
                  : title(server);
              const caption = server.isAuto
                ? ""
                : [server.city, server.protocol].filter(Boolean).join(" · ");
              return (
                <li key={server.id}>
                  <button
                    type="button"
                    className="tray-popup-profile"
                    title={server.isAuto ? label : server.name}
                    aria-pressed={server.id === selected?.id}
                    disabled={changing || operationBusy}
                    onClick={() =>
                      setChoice({ id: server.id, selectedId: state.selectedId })
                    }
                  >
                    <span
                      className="tray-popup-profile-icon"
                      aria-hidden="true"
                    >
                      <ServerIcon server={server} />
                    </span>
                    <span className="tray-popup-profile-copy">
                      <strong>{label}</strong>
                      {caption && <small title={caption}>{caption}</small>}
                    </span>
                    <span
                      className={`tray-popup-latency ${server.ping == null ? "" : pingClass(server)}`}
                      title={
                        server.ping == null
                          ? undefined
                          : pingDescription(server)
                      }
                    >
                      {server.ping == null ? "n/a" : `${server.ping} мс`}
                    </span>
                    <Check
                      className="tray-popup-selected"
                      size={14}
                      strokeWidth={2.4}
                      aria-hidden="true"
                    />
                  </button>
                </li>
              );
            })}
          </ul>
        ) : (
          <p>Добавьте подписку в приложении.</p>
        )}
      </section>

      <button
        type="button"
        className="tray-popup-primary"
        data-online={connected && !switching}
        disabled={
          disconnecting ||
          (!connecting && (operationBusy || (!selected && !connected)))
        }
        onClick={connect}
      >
        <Power size={17} aria-hidden="true" />
        {actionText}
      </button>

      <footer className="tray-popup-footer">
        <button type="button" onClick={() => windowAction("show-main")}>
          <ArrowUpRight size={16} aria-hidden="true" />
          Открыть приложение
        </button>
        <button
          type="button"
          disabled={!native}
          onClick={() => windowAction("quit")}
        >
          <LogOut size={15} aria-hidden="true" />
          Выйти из AQQUMA
        </button>
      </footer>

      {notice && (
        <div className="tray-popup-notice" data-error={notice.error}>
          <span role={notice.error ? "alert" : "status"}>{notice.text}</span>
          <button
            type="button"
            onClick={() => setNotice(null)}
            aria-label="Скрыть уведомление"
          >
            <X size={15} aria-hidden="true" />
          </button>
        </div>
      )}
    </main>
  );
}
