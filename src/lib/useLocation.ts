import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type Dispatch,
  type SetStateAction,
} from "react";
import { call, native } from "./api";
import type { Snapshot, UserLocation } from "./types";
export function useLocation(
  enabled: boolean,
  state: Snapshot,
  setState: Dispatch<SetStateAction<Snapshot>>,
  notify: (text: string, error?: boolean) => void,
) {
  const [locating, setLocating] = useState(false),
    attempted = useRef(false),
    pending = useRef(false);
  const refresh = useCallback(
    async (silent = false) => {
      if (pending.current) return;
      pending.current = true;
      setLocating(true);
      try {
        let position: GeolocationPosition | null = null;
        if (navigator.geolocation)
          try {
            position = await new Promise<GeolocationPosition>(
              (resolve, reject) =>
                navigator.geolocation.getCurrentPosition(resolve, reject, {
                  enableHighAccuracy: false,
                  timeout: 6500,
                  maximumAge: 300000,
                }),
            );
          } catch {}
        if (position) {
          const location: UserLocation = {
            lat: position.coords.latitude,
            lng: position.coords.longitude,
            label: "Местоположение устройства",
            source: "device",
            accuracyM: position.coords.accuracy,
            updatedAt: Math.floor(Date.now() / 1000),
          };
          if (native) setState(await call("set_user_location", { location }));
          else setState((s) => ({ ...s, userLocation: location }));
        } else if (native) setState(await call("locate_user"));
        else if (!silent) notify("Разрешите браузеру доступ к местоположению.");
      } catch (error) {
        if (!silent) notify(String(error));
      } finally {
        pending.current = false;
        setLocating(false);
      }
    },
    [setState, notify],
  );
  useEffect(() => {
    if (
      !enabled ||
      attempted.current ||
      state.status !== "disconnected" ||
      state.userLocation
    )
      return;
    attempted.current = true;
    void refresh(true);
  }, [enabled, state.status, state.userLocation, refresh]);
  return { locating, refresh };
}
