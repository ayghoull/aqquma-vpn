import { useEffect, useMemo, useState } from "react";
import {
  AppWindow,
  Check,
  CheckSquare,
  FolderOpen,
  Loader2,
  Plus,
  RefreshCw,
  Search,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { call, native } from "../lib/api";
import type { Application, Routing } from "../lib/types";
import { Dialog, Select } from "./Controls";
const demoApps: Application[] = [
  {
    name: "Firefox",
    path: "C:\\Program Files\\Mozilla Firefox\\firefox.exe",
    source: "running",
  },
  {
    name: "Discord",
    path: "C:\\Programs\\Discord\\Discord.exe",
    source: "running",
  },
  {
    name: "Steam",
    path: "C:\\Program Files (x86)\\Steam\\steam.exe",
    source: "running",
  },
  {
    name: "Telegram",
    path: "C:\\Programs\\Telegram\\Telegram.exe",
    source: "running",
  },
];
function key(a: Application) {
  return a.path.toLowerCase();
}
function merge(base: Application[], added: Application[]) {
  const map = new Map(base.map((a) => [key(a), a]));
  for (const a of added) map.set(key(a), a);
  return [...map.values()];
}
function Picker({
  existing,
  onAdd,
  onClose,
}: {
  existing: Application[];
  onAdd: (apps: Application[]) => void;
  onClose: () => void;
}) {
  const [source, setSource] = useState<"running" | "installed" | "path">(
    "running",
  );
  const [items, setItems] = useState<Application[]>([]);
  const [selected, setSelected] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [query, setQuery] = useState("");
  const [paths, setPaths] = useState("");
  const [revision, setRevision] = useState(0);
  const existingPaths = useMemo(() => new Set(existing.map(key)), [existing]);
  useEffect(() => {
    if (source === "path") return;
    let active = true;
    setLoading(true);
    setError("");
    (native
      ? call<Application[]>("list_applications", { source })
      : Promise.resolve(demoApps.map((a) => ({ ...a, source })))
    )
      .then((items) => {
        if (active) setItems(items);
      })
      .catch((e) => {
        if (active) setError(String(e));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [source, revision]);
  const filtered = items.filter((a) =>
    `${a.name} ${a.path}`.toLowerCase().includes(query.toLowerCase()),
  );
  const selectedItems = items.filter(
    (a) => selected.has(key(a)) && !existingPaths.has(key(a)),
  );
  function toggle(a: Application) {
    const k = key(a);
    setSelected((s) => {
      const n = new Set(s);
      if (n.has(k)) n.delete(k);
      else n.add(k);
      return n;
    });
  }
  async function browse() {
    setError("");
    if (!native) {
      setError("Выбор файла доступен в Windows-приложении.");
      return;
    }
    try {
      const apps = await call<Application[]>("pick_applications");
      if (apps.length) {
        onAdd(apps);
        onClose();
      }
    } catch (e) {
      setError(String(e));
    }
  }
  function manual() {
    const lines = paths
      .split(/\r?\n/)
      .map((s) => s.trim().replace(/^"|"$/g, ""))
      .filter(Boolean);
    if (!lines.length) return;
    for (const p of lines) {
      if (
        !/^[A-Za-z]:[\\/].+\.exe$/i.test(p) ||
        /[\x00-\x1F<>"|*?]/.test(p) ||
        p.split(/[\\/]/).includes("..")
      ) {
        setError("Нужен полный путь к EXE, без аргументов запуска.");
        return;
      }
    }
    onAdd(
      lines.map((path) => ({
        name: path
          .split(/[\\/]/)
          .pop()!
          .replace(/\.exe$/i, ""),
        path,
        source: "path",
      })),
    );
    onClose();
  }
  return (
    <Dialog title="Добавить приложения" onClose={onClose}>
      <div className="app-picker">
        <div
          className="picker-tabs"
          role="tablist"
          aria-label="Источник приложений"
        >
          {[
            { id: "running" as const, label: "Запущенные" },
            { id: "installed" as const, label: "Установленные" },
            { id: "path" as const, label: "По пути" },
          ].map((tab) => (
            <button
              key={tab.id}
              role="tab"
              aria-selected={source === tab.id}
              onClick={() => {
                setSource(tab.id);
                setError("");
                setSelected(new Set());
              }}
            >
              {tab.label}
            </button>
          ))}
        </div>
        {source === "path" ? (
          <div className="path-picker">
            <p>
              Выберите несколько EXE-файлов или вставьте пути — по одному на
              строку.
            </p>
            <button className="button button-subtle full" onClick={browse}>
              <FolderOpen size={17} />
              Выбрать EXE-файлы
            </button>
            <label htmlFor="application-paths">Полные пути к приложениям</label>
            <textarea
              id="application-paths"
              value={paths}
              onChange={(e) => {
                setPaths(e.target.value);
                setError("");
              }}
              placeholder={
                "C:\\Program Files\\Browser\\browser.exe\nC:\\Programs\\Chat\\chat.exe"
              }
              spellCheck={false}
            />
            <button
              className="button button-white full"
              onClick={manual}
              disabled={!paths.trim()}
            >
              <Plus size={16} />
              Добавить по пути
            </button>
          </div>
        ) : (
          <>
            <div className="picker-search">
              <Search size={16} />
              <input
                aria-label="Поиск приложений"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Название или путь"
              />
              <button
                className="icon-button"
                aria-label="Обновить список приложений"
                onClick={() => setRevision((v) => v + 1)}
                disabled={loading}
              >
                <RefreshCw size={15} />
              </button>
            </div>
            <div className="picker-toolbar">
              <span>
                {native ? "Выберите одно или несколько" : "Примеры приложений"}
              </span>
              <button
                className="text-button"
                onClick={() =>
                  setSelected(
                    new Set(
                      filtered
                        .filter((a) => !existingPaths.has(key(a)))
                        .map(key),
                    ),
                  )
                }
              >
                Выбрать найденные
              </button>
            </div>
            <div className="picker-list">
              {loading ? (
                <div className="picker-loading">
                  <Loader2 className="spin" size={23} />
                  <p>Читаем список Windows…</p>
                </div>
              ) : filtered.length ? (
                filtered.map((a) => (
                  <button
                    className={`picker-app ${selected.has(key(a)) ? "selected" : ""}`}
                    key={key(a)}
                    role="checkbox"
                    aria-checked={
                      selected.has(key(a)) || existingPaths.has(key(a))
                    }
                    disabled={existingPaths.has(key(a))}
                    onClick={() => toggle(a)}
                  >
                    <span
                      className={`picker-check ${selected.has(key(a)) || existingPaths.has(key(a)) ? "checked" : ""}`}
                      aria-hidden="true"
                    >
                      {(selected.has(key(a)) || existingPaths.has(key(a))) && (
                        <Check size={14} />
                      )}
                    </span>
                    <span className="application-symbol">
                      {a.icon ? (
                        <img src={a.icon} alt="" />
                      ) : (
                        <AppWindow size={24} />
                      )}
                    </span>
                    <span>
                      <strong>{a.name}</strong>
                      <small>{a.path.split(/[\\/]/).pop()}</small>
                    </span>
                  </button>
                ))
              ) : (
                <p className="picker-empty">
                  Приложения не найдены. Можно добавить по пути.
                </p>
              )}
            </div>
            <button
              className="button button-white full"
              onClick={() => {
                onAdd(selectedItems);
                onClose();
              }}
              disabled={!selectedItems.length || loading}
            >
              <Plus size={16} />
              Добавить выбранные
              {selectedItems.length ? ` · ${selectedItems.length}` : ""}
            </button>
          </>
        )}
        {error && (
          <p className="form-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

export default function Applications({
  routing,
  mode,
  busy,
  onChange,
  onEnableTun,
}: {
  routing: Routing;
  mode: import("../lib/types").ConnectionMode;
  busy: boolean;
  onChange: (r: Routing) => void;
  onEnableTun: () => void;
}) {
  const [picker, setPicker] = useState(false);
  const edit = (apps: Application[]) =>
    onChange({ ...routing, appMode: apps.length ? "rules" : "off", apps });
  return (
    <section className="routing-card programs-card">
      <h2>Программы</h2>
      <div className="configured-apps">
        {routing.apps.map((a) => (
          <div className="configured-app" key={key(a)}>
            <span className="application-symbol">
              {a.icon ? <img src={a.icon} alt="" /> : <AppWindow size={24} />}
            </span>
            <div className="configured-app-name">
              <strong title={a.name}>{a.name}</strong>
              <small title={a.path}>{a.path.split(/[\\/]/).pop()}</small>
              <button
                type="button"
                className="text-button app-match"
                disabled={busy}
                aria-pressed={a.matchByName ?? false}
                aria-label={`Совпадение по имени · ${a.name}`}
                onClick={() =>
                  edit(
                    routing.apps.map((app) =>
                      key(app) === key(a)
                        ? { ...app, matchByName: !a.matchByName }
                        : app,
                    ),
                  )
                }
              >
                {a.matchByName ? "По имени EXE" : "По полному пути"}
              </button>
            </div>
            <div className="app-action" aria-label={"Маршрут " + a.name}>
              {(
                [
                  { value: "proxy", label: "Через VPN" },
                  { value: "direct", label: "Напрямую" },
                ] as const
              ).map((option) => (
                <button
                  key={option.value}
                  aria-pressed={
                    (a.action ||
                      (routing.appMode === "exclude" ? "direct" : "proxy")) ===
                    option.value
                  }
                  onClick={() =>
                    edit(
                      routing.apps.map((v) =>
                        key(v) === key(a) ? { ...v, action: option.value } : v,
                      ),
                    )
                  }
                >
                  {option.label}
                </button>
              ))}
            </div>
            <button
              className="icon-button"
              aria-label={"Удалить приложение " + a.name}
              onClick={() =>
                edit(routing.apps.filter((v) => key(v) !== key(a)))
              }
            >
              <X size={20} />
            </button>
          </div>
        ))}
      </div>
      {routing.apps.length > 0 && mode !== "tun" && (
        <div className="tun-callout">
          <span>Для правил программ нужен TUN.</span>
          <button onClick={onEnableTun} disabled={busy}>
            Включить TUN
          </button>
        </div>
      )}
      <button
        className="add-program"
        onClick={() => setPicker(true)}
        disabled={busy || routing.apps.length >= 256}
      >
        <Plus size={22} />
        Добавить программы
      </button>
      {picker && (
        <Picker
          existing={routing.apps}
          onAdd={(apps) =>
            edit(
              merge(
                routing.apps,
                apps.map((a) => ({ ...a, action: "proxy" as const })),
              ).slice(0, 256),
            )
          }
          onClose={() => setPicker(false)}
        />
      )}
    </section>
  );
}
