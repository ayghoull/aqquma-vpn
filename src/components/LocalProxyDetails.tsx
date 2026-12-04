import { useState } from "react";
import { Copy } from "lucide-react";
import { call } from "../lib/api";
import type { LocalProxy } from "../lib/types";

export default function LocalProxyDetails({
  connected,
  busy,
}: {
  connected: boolean;
  busy: boolean;
}) {
  const [access, setAccess] = useState<LocalProxy | null>(null);
  const [message, setMessage] = useState("");
  if (!connected)
    return (
      <p>Подключись, чтобы получить адрес, логин и пароль HTTP / SOCKS5.</p>
    );
  return (
    <div className="local-proxy-details">
      <button
        className="text-button"
        disabled={busy}
        onClick={async () => {
          setMessage("");
          if (access) {
            setAccess(null);
            return;
          }
          try {
            setAccess(await call<LocalProxy>("local_proxy_access"));
          } catch (error) {
            setMessage(String(error));
          }
        }}
      >
        {access ? "Скрыть данные прокси" : "Показать данные прокси"}
      </button>
      {access && (
        <dl className="proxy-values">
          {(
            [
              ["Адрес", access.address],
              ["Логин", access.username],
              ["Пароль", access.password],
            ] as const
          ).map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>
                <code>{value}</code>
                <button
                  className="icon-button"
                  aria-label={`Скопировать · ${label}`}
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(value);
                      setMessage("Скопировано");
                    } catch {
                      setMessage("Не удалось скопировать");
                    }
                  }}
                >
                  <Copy size={16} />
                </button>
              </dd>
            </div>
          ))}
        </dl>
      )}
      {message && <p role="status">{message}</p>}
    </div>
  );
}
