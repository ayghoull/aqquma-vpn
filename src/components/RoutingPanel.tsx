import { useEffect, useState } from "react";
import { Check, Plus, RefreshCw, Trash2 } from "lucide-react";
import type {
  ConnectionMode,
  CustomRule,
  NetworkReport,
  Routing,
} from "../lib/types";
import { Select, Toggle } from "./Controls";
import Applications from "./Applications";
const scenarios = [
  {
    id: "smart",
    name: "Умный",
    description: "Российские сайты напрямую, остальные через VPN.",
  },
  {
    id: "global",
    name: "Всё через VPN",
    description: "Весь интернет через выбранный сервер.",
  },
  {
    id: "blocked",
    name: "Только выбранные",
    description: "Ресурсы из списка через VPN, остальные напрямую.",
  },
] as const;
function editable(routing: Routing): Routing {
  return {
    ...routing,
    apps: routing.apps.map((a) => ({
      ...a,
      action:
        routing.appMode === "exclude"
          ? "direct"
          : routing.appMode === "include"
            ? "proxy"
            : a.action || "proxy",
    })),
  };
}
export default function RoutingPanel({
  routing,
  mode,
  network,
  catalogVersion,
  busy,
  onApply,
  onUpdate,
}: {
  routing: Routing;
  mode: ConnectionMode;
  network: NetworkReport | null;
  catalogVersion: string;
  busy: boolean;
  onApply: (r: Routing, mode?: ConnectionMode) => Promise<unknown>;
  onUpdate: () => void;
}) {
  const [draft, setDraft] = useState(() => editable(routing)),
    [rule, setRule] = useState<CustomRule>({
      id: "",
      kind: "domain_suffix",
      value: "",
      action: "proxy",
    });
  useEffect(() => setDraft(editable(routing)), [routing]);
  return (
    <section className="content-page unified-routing">
      <div className="page-heading routing-heading">
        <h1>Маршрутизация</h1>
        <button
          className="button button-white"
          disabled={busy}
          onClick={() => onApply(draft)}
        >
          <Check size={20} />
          Применить
        </button>
      </div>
      <div className="unified-grid">
        <div className="routing-stack">
          <section className="routing-card">
            <h2>Как пускать трафик</h2>
            <div className="scenario-list">
              {scenarios.map((s) => (
                <button
                  key={s.id}
                  className={draft.preset === s.id ? "selected" : ""}
                  aria-label={s.name}
                  aria-pressed={draft.preset === s.id}
                  onClick={() => setDraft((r) => ({ ...r, preset: s.id }))}
                >
                  <span className="radio">
                    {draft.preset === s.id && <i />}
                  </span>
                  <span>
                    <strong>{s.name}</strong>
                    <p>{s.description}</p>
                  </span>
                </button>
              ))}
            </div>
          </section>
          <section className="routing-card">
            <div className="setting-row">
              <div>
                <strong>Локальные адреса напрямую</strong>
                <p>
                  Разрешить доступ к частным адресам для трафика, который
                  обрабатывает клиент.
                </p>
              </div>
              <Toggle
                label="Доступ к локальной сети"
                on={draft.allowLan ?? true}
                onClick={() =>
                  setDraft((r) => ({ ...r, allowLan: !(r.allowLan ?? true) }))
                }
              />
            </div>
            <div className="setting-row">
              <strong>Реклама и трекеры</strong>
              <Toggle
                label="Блокировать рекламу и трекеры"
                on={draft.blockAds}
                onClick={() =>
                  setDraft((r) => ({ ...r, blockAds: !r.blockAds }))
                }
              />
            </div>
            <div className="setting-row">
              <div>
                <strong>Торренты напрямую</strong>
                <p>
                  BitTorrent и известные торрент-клиенты в TUN используют
                  обычное подключение.
                </p>
              </div>
              <Toggle
                label="Торренты напрямую"
                on={draft.torrentDirect}
                onClick={() =>
                  setDraft((r) => ({ ...r, torrentDirect: !r.torrentDirect }))
                }
              />
            </div>
            <button className="text-button" onClick={onUpdate} disabled={busy}>
              <RefreshCw size={18} />
              Обновить наборы правил
            </button>
            {catalogVersion && (
              <span className="routing-catalog-version">
                Набор {catalogVersion}
              </span>
            )}
          </section>
        </div>
        <Applications
          routing={draft}
          mode={mode}
          busy={busy}
          onChange={setDraft}
          onEnableTun={() => onApply(draft, "tun")}
        />
      </div>
      {network && (
        <details className="routing-card network-report">
          <summary>Применённые DNS и маршруты</summary>
          <dl>
            {network.dns.map((dns) => (
              <div key={dns.tag}>
                <dt>
                  {dns.tag === network.bootstrapDns
                    ? "DNS напрямую"
                    : "DNS через VPN"}
                  {dns.tag === network.defaultDns ? " · основной" : ""}
                </dt>
                <dd>
                  <code>{dns.server}</code> ·{" "}
                  {dns.kind === "https" ? "DoH" : dns.kind.toUpperCase()} ·{" "}
                  {dns.viaProxy ? "через VPN" : "напрямую"}
                </dd>
              </div>
            ))}
            <div>
              <dt>Маршрут по умолчанию</dt>
              <dd>
                {network.defaultOutbound === "proxy" ? "Через VPN" : "Напрямую"}
              </dd>
            </div>
            <div>
              <dt>Правило для частных адресов</dt>
              <dd>{network.lanDirect ? "Напрямую" : "Блокировать"}</dd>
            </div>
            <div>
              <dt>Стратегия DNS</dt>
              <dd>
                {network.ipStrategy === "prefer_ipv4"
                  ? "Предпочитать IPv4"
                  : network.ipStrategy || "По умолчанию"}
              </dd>
            </div>
            <div>
              <dt>Активные правила</dt>
              <dd>
                {network.routeRules} · геонаборов {network.ruleSets}
              </dd>
            </div>
          </dl>
        </details>
      )}
      <section className="routing-card domain-card">
        <div className="section-heading">
          <h2>Сайты и сети</h2>
          <span>{draft.custom.length} / 128</span>
        </div>
        {draft.custom.length > 0 && (
          <div className="custom-rules">
            {draft.custom.map((r) => (
              <div className="custom-rule" key={r.id}>
                <code>{r.value}</code>
                <span>
                  {r.action === "proxy"
                    ? "Через VPN"
                    : r.action === "direct"
                      ? "Напрямую"
                      : "Блокировать"}
                </span>
                <button
                  className="icon-button"
                  aria-label={"Удалить правило " + r.value}
                  onClick={() =>
                    setDraft((d) => ({
                      ...d,
                      custom: d.custom.filter((v) => v.id !== r.id),
                    }))
                  }
                >
                  <Trash2 size={18} />
                </button>
              </div>
            ))}
          </div>
        )}
        <div className="domain-form">
          <Select
            label="Тип правила"
            value={rule.kind}
            onChange={(kind) => setRule((r) => ({ ...r, kind }))}
            options={[
              { value: "domain_suffix", label: "Домен и поддомены" },
              { value: "domain", label: "Точный домен" },
              { value: "ip_cidr", label: "IP-подсеть" },
            ]}
          />
          <input
            aria-label="Адрес правила"
            placeholder={
              rule.kind === "ip_cidr" ? "192.0.2.0/24" : "example.com"
            }
            value={rule.value}
            onChange={(e) => setRule((r) => ({ ...r, value: e.target.value }))}
          />
          <Select
            label="Действие правила"
            placement="up"
            value={rule.action}
            onChange={(action) => setRule((r) => ({ ...r, action }))}
            options={[
              { value: "proxy", label: "Через VPN" },
              { value: "direct", label: "Напрямую" },
              { value: "block", label: "Блокировать" },
            ]}
          />
          <button
            className="button button-subtle"
            aria-label="Добавить правило"
            disabled={!rule.value.trim() || draft.custom.length >= 128}
            onClick={() => {
              setDraft((d) => ({
                ...d,
                custom: [
                  ...d.custom,
                  {
                    ...rule,
                    id: crypto.randomUUID(),
                    value: rule.value.trim().toLowerCase(),
                  },
                ],
              }));
              setRule((r) => ({ ...r, value: "" }));
            }}
          >
            <Plus size={20} />
          </button>
        </div>
      </section>
    </section>
  );
}
