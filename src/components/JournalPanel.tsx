import { useEffect, useState } from "react";
import { ChevronRight, Send, Terminal, Trash2 } from "lucide-react";
import { call, native } from "../lib/api";
import type { ConnectionLogEntry, LogEntry, Snapshot } from "../lib/types";

const routeNames: Record<string, string> = {
  proxy: "Через VPN",
  direct: "Напрямую",
  dns: "DNS",
  block: "Заблокировано",
};
const errors: Record<string, string> = {
  connection_reset: "Соединение сброшено",
  connection_refused: "Сервер отклонил соединение",
  dns_timeout: "DNS не ответил вовремя",
  dns_error: "Не удалось получить адрес",
  timeout: "Истекло время ожидания",
  certificate_error: "Ошибка сертификата",
  handshake_error: "Ошибка рукопожатия",
  network_unreachable: "Сеть недоступна",
  rule_rejected: "Остановлено правилом",
  closed: "Соединение закрыто",
  other_error: "Ошибка ядра",
};

const timeoutLine =
  /\bERROR \[\d+ [^\]]+\] connection: open connection to \S+ using (outbound\/\S+): .*(?:context deadline exceeded|i\/o timeout)$/;

function groupLogs(logs: LogEntry[]) {
  const groups: { entries: LogEntry[]; outbound?: string }[] = [];
  for (const entry of logs) {
    const outbound =
      entry.level === "error"
        ? timeoutLine.exec(entry.message)?.[1]
        : undefined;
    const previous = groups.at(-1);
    const first = previous?.entries[0];
    if (
      outbound &&
      previous?.outbound === outbound &&
      first &&
      first.connectionGeneration === entry.connectionGeneration &&
      Math.abs(entry.time - first.time) <= 3
    ) {
      previous.entries.push(entry);
    } else {
      groups.push({ entries: [entry], outbound });
    }
  }
  return groups;
}

function LogTime({ entry }: { entry: LogEntry }) {
  return <time>{new Date(entry.time * 1000).toLocaleTimeString("ru-RU")}</time>;
}

function LogLine({ entry }: { entry: LogEntry }) {
  return (
    <div className={`log-line log-${entry.level}`}>
      <LogTime entry={entry} />
      <span>{entry.level.toUpperCase()}</span>
      <code>{entry.message}</code>
    </div>
  );
}

export default function JournalPanel({
  state,
  busy,
  onClear,
  onRecord,
  onSend,
  canSend,
}: {
  state: Snapshot;
  busy: boolean;
  onClear: () => void;
  onRecord: () => void;
  onSend: () => void;
  canSend: boolean;
}) {
  const [history, setHistory] = useState(false);
  const [connections, setConnections] = useState(false);
  const [rows, setRows] = useState<ConnectionLogEntry[]>([]);
  useEffect(() => {
    if (!native || !connections) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    const refresh = async () => {
      try {
        const entries = await call<ConnectionLogEntry[]>("get_connection_log");
        if (active) setRows(entries);
      } finally {
        if (active)
          timer = setTimeout(() => {
            void refresh().catch(() => undefined);
          }, 1000);
      }
    };
    void refresh().catch(() => undefined);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  }, [connections]);
  const current = state.logs.filter(
    (entry) => entry.connectionGeneration === state.connectionGeneration,
  );
  const hasHistory = current.length < state.logs.length;
  const groups = groupLogs(history ? state.logs : current);

  return (
    <section className="content-page">
      <div className="page-heading">
        <h1>Журнал</h1>
      </div>
      <div className="journal-views" aria-label="Вид журнала">
        <button
          className="text-button"
          aria-pressed={!connections}
          onClick={() => setConnections(false)}
        >
          Ядро
        </button>
        <button
          className="text-button"
          aria-pressed={connections}
          onClick={() => setConnections(true)}
        >
          Подключения
        </button>
      </div>
      {connections ? (
        <>
          <div className="console-heading">
            <span>
              {state.preferences.recordConnections
                ? "Запись включена"
                : "Запись выключена"}
            </span>
            <div className="console-actions">
              <button
                className="text-button"
                disabled={busy || !canSend}
                onClick={onRecord}
              >
                {state.preferences.recordConnections
                  ? "Остановить запись"
                  : "Включить запись"}
              </button>
              <button
                className="text-button"
                disabled={busy || !canSend || !rows.length}
                onClick={async () => {
                  await call<void>("clear_connection_log");
                  setRows([]);
                }}
              >
                <Trash2 size={14} /> Очистить
              </button>
              <button
                className="text-button"
                disabled={
                  busy ||
                  !canSend ||
                  !state.preferences.sendDiagnostics ||
                  (!rows.length &&
                    !(
                      state.status === "connected" &&
                      state.preferences.mode === "tun"
                    ))
                }
                onClick={onSend}
              >
                <Send size={14} /> Отправить журнал
              </button>
            </div>
          </div>
          <p className="journal-privacy">
            В подробный отчёт входят домены и причины ошибок.{" "}
            {state.preferences.sendDiagnostics
              ? "Отправка только вручную."
              : "Разрешите отправку в «Настройки → Приложение»."}
          </p>
          <div
            className="console connection-console"
            role="log"
            aria-label="Журнал подключений"
          >
            {rows.length ? (
              rows.map((row) => (
                <div
                  className="connection-log-row"
                  key={`${row.session}-${row.id}`}
                >
                  <time>
                    {new Date(row.time * 1000).toLocaleTimeString("ru-RU")}
                  </time>
                  <code>
                    {row.domain
                      ? row.domain + (row.port ? ":" + row.port : "")
                      : row.destination || "Адрес неизвестен"}
                  </code>
                  <span>
                    {routeNames[row.path || ""] || "Маршрут неизвестен"}
                    {row.transport && row.transport !== "direct"
                      ? " · " + row.transport
                      : ""}
                    {row.rule !== null ? " · №" + (row.rule + 1) : ""}
                  </span>
                  <span className={row.error ? "connection-log-error" : ""}>
                    {row.error
                      ? errors[row.error] || "Ошибка ядра"
                      : "Попытка соединения"}
                  </span>
                </div>
              ))
            ) : (
              <div className="console-empty">
                <Terminal size={25} />
                <p>Включите запись и откройте нужный сайт.</p>
              </div>
            )}
          </div>
        </>
      ) : (
        <>
          <div className="console-heading">
            <span>
              <Terminal size={15} />
              {state.coreVersion}
            </span>
            <div className="console-actions">
              {hasHistory && (
                <button
                  className="text-button"
                  onClick={() => setHistory(!history)}
                >
                  {history ? "Скрыть предыдущие" : "Показать предыдущие"}
                </button>
              )}
              <button className="text-button" disabled={busy} onClick={onClear}>
                <Trash2 size={13} />
                Очистить
              </button>
            </div>
          </div>
          <div className="console" role="log" aria-label="Журнал ядра">
            {groups.length ? (
              groups.map(({ entries }, index) => {
                const first = entries[0];
                const key = `${first.time}-${index}`;
                if (entries.length === 1)
                  return <LogLine key={key} entry={first} />;
                return (
                  <details key={key} className="log-burst">
                    <summary className="log-line log-error">
                      <LogTime entry={first} />
                      <span>ERROR</span>
                      <code>
                        <ChevronRight size={14} aria-hidden="true" />
                        Тайм-аут соединения ×{entries.length}
                      </code>
                    </summary>
                    <div className="log-details">
                      {entries.map((entry, i) => (
                        <LogLine key={i} entry={entry} />
                      ))}
                    </div>
                  </details>
                );
              })
            ) : (
              <div className="console-empty">
                <Terminal size={25} />
                <p>
                  {hasHistory
                    ? "В текущем подключении пока нет событий."
                    : "События появятся при подключении."}
                </p>
              </div>
            )}
          </div>
        </>
      )}
    </section>
  );
}
