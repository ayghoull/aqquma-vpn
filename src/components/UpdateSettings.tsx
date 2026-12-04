import { useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Check, Download, Loader2, RefreshCw, Undo2 } from "lucide-react";
import { call, native } from "../lib/api";
import type { Preferences, Snapshot } from "../lib/types";
import { Toggle } from "./Controls";
import { appVersion } from "../lib/version";

interface CoreInfo {
  kind: string;
  current: string;
  latest: string | null;
  available: boolean;
  custom: boolean;
  error: string | null;
}
interface AppInfo {
  available: boolean;
  current: string;
  latest: string | null;
  notes: string | null;
}
export default function UpdateSettings({
  state,
  save,
}: {
  state: Snapshot;
  save: (changes: Partial<Preferences>) => unknown;
}) {
  const [cores, setCores] = useState<CoreInfo[]>([
    {
      kind: "sing-box",
      current: "1.14.6",
      latest: null,
      available: false,
      custom: false,
      error: null,
    },
    {
      kind: "xray",
      current: "26.11.9",
      latest: null,
      available: false,
      custom: false,
      error: null,
    },
  ]);
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [repository, setRepository] = useState("");
  const [savedRepository, setSavedRepository] = useState("");
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  const [error, setError] = useState(false);
  const [progress, setProgress] = useState<number | null>(null);
  const idle = state.status === "disconnected" || state.status === "error";
  useEffect(() => {
    if (!native) return;
    let disposed = false;
    Promise.all([
      call<CoreInfo[]>("core_versions"),
      call<{ repository: string }>("update_channel"),
    ])
      .then(([versions, channel]) => {
        if (!disposed) {
          setCores(versions);
          setRepository(channel.repository);
          setSavedRepository(channel.repository);
        }
      })
      .catch((e) => {
        if (!disposed) {
          setMessage(String(e));
          setError(true);
        }
      });
    const off = listen<{ downloaded: number; total: number | null }>(
      "update-progress",
      (e) => {
        if (!disposed)
          setProgress(
            e.payload.total
              ? Math.min(100, (100 * e.payload.downloaded) / e.payload.total)
              : 0,
          );
      },
    );
    return () => {
      disposed = true;
      void off.then((f) => f());
    };
  }, []);
  async function run(id: string, action: () => Promise<void>) {
    if (busy) return;
    setBusy(id);
    setMessage("");
    setError(false);
    try {
      await action();
    } catch (e) {
      setMessage(String(e));
      setError(true);
    } finally {
      setBusy("");
      setProgress(null);
    }
  }
  const spinner = (id: string) =>
    busy === id ? (
      <Loader2 size={18} className="spin" />
    ) : (
      <RefreshCw size={18} />
    );
  return (
    <>
      <section
        className="settings-section update-section"
        aria-label="Обновления ядер"
      >
        <div className="update-title">
          <h2>Ядра</h2>
          <button
            className="button button-subtle"
            disabled={!!busy || !native}
            onClick={() =>
              run("cores", async () => {
                const result = await call<CoreInfo[]>("check_core_updates");
                setCores(result);
                if (result.every((c) => !c.error && !c.available))
                  setMessage("Установлены последние стабильные версии ядер");
              })
            }
          >
            {spinner("cores")} Проверить ядра
          </button>
        </div>
        {cores.map((c) => (
          <div className="update-item" key={c.kind}>
            <div>
              <strong>
                {c.kind === "xray" ? "Xray-core" : "sing-box"}
                <span className="update-version">{c.current}</span>
              </strong>
              <p className={c.error ? "update-status error" : ""}>
                {c.error ||
                  (c.available
                    ? `Доступно ${c.latest}`
                    : c.latest
                      ? "Последняя стабильная версия"
                      : c.kind === "xray"
                        ? "Транспорт XHTTP"
                        : "Туннель и основные протоколы")}
              </p>
            </div>
            <div className="update-actions" style={{ flex: "0 0 auto" }}>
              {c.custom && (
                <button
                  className="button button-subtle"
                  disabled={!!busy || !idle}
                  title="Вернуть ядро из установщика"
                  onClick={() =>
                    run(c.kind, async () => {
                      setCores(
                        await call<CoreInfo[]>("restore_bundled_core", {
                          kind: c.kind,
                        }),
                      );
                      setMessage("Возвращена встроенная версия ядра");
                    })
                  }
                >
                  <Undo2 size={18} /> Вернуть
                </button>
              )}
              <button
                className="button button-subtle"
                disabled={!!busy || !c.available || !idle || !native}
                onClick={() =>
                  run(c.kind, async () => {
                    setCores(
                      await call<CoreInfo[]>("install_core_update", {
                        kind: c.kind,
                      }),
                    );
                    setMessage("Ядро обновлено и проверено");
                  })
                }
              >
                {busy === c.kind ? (
                  <Loader2 className="spin" size={18} />
                ) : (
                  <Download size={18} />
                )}{" "}
                Обновить
              </button>
            </div>
          </div>
        ))}
        {!idle && (
          <p className="update-status">Для установки ядра отключи VPN.</p>
        )}
      </section>
      <section
        className="settings-section update-section"
        aria-label="Обновления AQQUMA VPN"
      >
        <div className="update-title">
          <h2>
            AQQUMA VPN <span className="update-version">{appVersion}</span>
          </h2>
          <button
            className="button button-subtle"
            disabled={!!busy || !native || !savedRepository}
            onClick={() =>
              run("app-check", async () => {
                const result = await call<AppInfo>("check_app_update");
                setAppInfo(result);
                setMessage(
                  result.available
                    ? `Доступна версия ${result.latest}`
                    : "Установлена последняя версия AQQUMA VPN",
                );
              })
            }
          >
            {spinner("app-check")} Проверить
          </button>
        </div>
        <div className="setting-row">
          <div>
            <strong>Проверять автоматически</strong>
            <p>Один раз при запуске приложения</p>
          </div>
          <Toggle
            label="Проверять обновления автоматически"
            on={state.preferences.autoCheckUpdates}
            onClick={() =>
              save({ autoCheckUpdates: !state.preferences.autoCheckUpdates })
            }
          />
        </div>
        <div className="setting-row">
          <div>
            <strong>Устанавливать автоматически</strong>
            <p>Только когда VPN отключён</p>
          </div>
          <Toggle
            label="Устанавливать обновления автоматически"
            on={state.preferences.autoUpdate}
            onClick={() => save({ autoUpdate: !state.preferences.autoUpdate })}
          />
        </div>
        {appInfo?.available && (
          <div className="update-item">
            <div>
              <strong>Новая версия {appInfo.latest}</strong>
              <p>
                {appInfo.notes?.slice(0, 400) || "Обновление готово к загрузке"}
              </p>
            </div>
            <button
              className="button button-primary"
              disabled={!!busy || !idle}
              onClick={() =>
                run("app-install", async () => {
                  setProgress(0);
                  await call("install_app_update");
                })
              }
            >
              <Download size={18} /> Установить
            </button>
          </div>
        )}
        {progress !== null && (
          <div
            className="update-progress"
            role="progressbar"
            aria-valuenow={Math.round(progress)}
            aria-label="Загрузка обновления"
          >
            <i style={{ width: `${progress}%` }} />
          </div>
        )}
        <div className="update-channel">
          <input
            aria-label="GitHub-репозиторий обновлений"
            placeholder="владелец/aqquma-vpn"
            value={repository}
            onChange={(e) => setRepository(e.target.value)}
            spellCheck={false}
          />
          <button
            className="button button-subtle"
            disabled={
              !!busy || !native || !repository || repository === savedRepository
            }
            onClick={() =>
              run("channel", async () => {
                const channel = await call<{ repository: string }>(
                  "set_update_channel",
                  {
                    repository: repository
                      .trim()
                      .replace(/^https:\/\/github\.com\//, "")
                      .replace(/\/$/, ""),
                  },
                );
                setRepository(channel.repository);
                setSavedRepository(channel.repository);
                setAppInfo(null);
                setMessage("Канал обновлений сохранён");
              })
            }
          >
            <Check size={18} /> Сохранить
          </button>
        </div>
        <p className="update-status">
          {savedRepository
            ? `GitHub · ${savedRepository}`
            : "Укажи репозиторий с выпусками AQQUMA VPN"}
          . Устанавливаются только обновления с подписью AQQUMA.
        </p>
      </section>
      {message && (
        <p role="status" className={`update-status ${error ? "error" : ""}`}>
          {message}
        </p>
      )}
    </>
  );
}
