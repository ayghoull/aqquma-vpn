import { useCallback, useEffect, useRef, useState } from "react";
import { call, empty, native, subscribe } from "./api";
import type { Snapshot } from "./types";
export function useVPN() {
  const [state, setState] = useState<Snapshot>(empty);
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error: boolean } | null>(
    null,
  );
  const operation = useRef(false);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const notify = useCallback((text: string, error = true) => {
    setNotice({ text, error });
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => setNotice(null), 7000);
  }, []);
  useEffect(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    if (native) {
      call("get_state")
        .then((s) => {
          if (!disposed) setState(s);
        })
        .catch((e) => notify(String(e)));
      subscribe(
        (s) => {
          if (!disposed) setState(s);
        },
        (metrics) => {
          if (!disposed) setState((s) => ({ ...s, ...metrics }));
        },
        (entry) => {
          if (!disposed)
            setState((s) => ({ ...s, logs: [...s.logs.slice(-255), entry] }));
        },
        (version) => {
          if (!disposed)
            notify(
              `Доступна AQQUMA VPN ${version}. Открой обновления в настройках.`,
              false,
            );
        },
      ).then((fn) => {
        if (disposed) fn();
        else off = fn;
      });
    }
    return () => {
      disposed = true;
      off?.();
      if (timer.current) clearTimeout(timer.current);
    };
  }, [notify]);
  const run = useCallback(
    async <T = Snapshot>(
      command: string,
      args?: Record<string, unknown>,
      success?: string,
    ): Promise<T | undefined> => {
      if (operation.current) return;
      operation.current = true;
      setBusy(true);
      try {
        const value = await call<T>(command, args);
        if (value && typeof value === "object" && "preferences" in value)
          setState(value as unknown as Snapshot);
        if (success) notify(success, false);
        return value;
      } catch (e) {
        notify(String(e));
        return undefined;
      } finally {
        operation.current = false;
        setBusy(false);
      }
    },
    [notify],
  );
  return {
    operationBusy: busy,
    state,
    setState,
    busy:
      busy || state.status === "connecting" || state.status === "disconnecting",
    notice,
    setNotice,
    notify,
    run,
  };
}
