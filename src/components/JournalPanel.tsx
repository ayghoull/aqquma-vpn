import { useState } from "react";
import { ChevronRight, Terminal, Trash2 } from "lucide-react";
import type { LogEntry, Snapshot } from "../lib/types";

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
}: {
  state: Snapshot;
  busy: boolean;
  onClear: () => void;
}) {
  const [history, setHistory] = useState(false);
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
    </section>
  );
}
