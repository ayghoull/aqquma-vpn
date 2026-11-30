import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Check, ChevronDown, X } from "lucide-react";

export function Toggle({
  on,
  label,
  onClick,
  disabled = false,
}: {
  on: boolean;
  label: string;
  onClick: () => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className={`switch ${on ? "is-on" : ""}`}
      role="switch"
      aria-label={label}
      aria-checked={on}
      disabled={disabled}
      onClick={onClick}
    >
      <span />
    </button>
  );
}
export function Dialog({
  title,
  onClose,
  children,
}: {
  title: string;
  onClose: () => void;
  children: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
    return () => ref.current?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      onCancel={onClose}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="dialog-inner">
        <div className="dialog-heading">
          <h2>{title}</h2>
          <button
            className="icon-button"
            aria-label="Закрыть"
            onClick={onClose}
          >
            <X size={18} />
          </button>
        </div>
        {children}
      </div>
    </dialog>
  );
}
export function Select<T extends string>({
  value,
  onChange,
  options,
  label,
  placement = "auto",
}: {
  value: T;
  onChange: (value: T) => void;
  options: { value: T; label: string }[];
  label: string;
  placement?: "auto" | "up" | "down";
}) {
  const [open, setOpen] = useState(false);
  const [index, setIndex] = useState(0);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const selected = options.find((o) => o.value === value);
  const [menuLayout, setMenuLayout] = useState({ up: false, maxHeight: 320 });
  useLayoutEffect(() => {
    if (!open || !button.current) return;
    const rect = button.current.getBoundingClientRect();
    const container = button.current.closest("dialog,.main-scroll");
    const bounds = container?.getBoundingClientRect();
    const above = rect.top - Math.max(8, bounds?.top ?? 8) - 8;
    const below =
      Math.min(innerHeight - 8, bounds?.bottom ?? innerHeight - 8) -
      rect.bottom -
      8;
    const desired = Math.min(320, options.length * 48 + 12);
    const up =
      placement === "up" ||
      (placement === "auto" && below < desired && above > below);
    setMenuLayout({
      up,
      maxHeight: Math.max(70, Math.min(320, up ? above : below)),
    });
  }, [open, placement, options.length]);
  useEffect(() => {
    if (!open) return;
    const close = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", close);
    return () => document.removeEventListener("pointerdown", close);
  }, [open]);
  function choose(v: T) {
    onChange(v);
    setOpen(false);
    button.current?.focus();
  }
  return (
    <div className="select-control" ref={root}>
      <button
        type="button"
        ref={button}
        className={`select-trigger ${open ? "open" : ""}`}
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        onClick={() => {
          setIndex(
            Math.max(
              0,
              options.findIndex((o) => o.value === value),
            ),
          );
          setOpen(!open);
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            setOpen(false);
            return;
          }
          if (["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) {
            e.preventDefault();
            setOpen(true);
            setIndex((i) =>
              e.key === "Home"
                ? 0
                : e.key === "End"
                  ? options.length - 1
                  : (i + (e.key === "ArrowDown" ? 1 : -1) + options.length) %
                    options.length,
            );
          }
          if (e.key === "Enter" && open) {
            e.preventDefault();
            choose(options[index].value);
          }
        }}
      >
        <span>{selected?.label}</span>
        <ChevronDown size={14} />
      </button>
      {open && (
        <div
          className={`select-menu ${menuLayout.up ? "opens-up" : ""}`}
          style={{ maxHeight: menuLayout.maxHeight }}
          role="listbox"
          aria-label={label}
        >
          {options.map((o, i) => (
            <button
              type="button"
              key={o.value}
              role="option"
              aria-selected={value === o.value}
              className={i === index ? "highlight" : ""}
              onPointerMove={() => setIndex(i)}
              onClick={() => choose(o.value)}
            >
              {o.label}
              {o.value === value && <Check size={14} />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
export function Flag({ country }: { country: string }) {
  const c = country.toUpperCase();
  let shapes: ReactNode;
  if (c === "FI" || c === "SE") {
    shapes = (
      <>
        <rect
          width="30"
          height="22"
          fill={c === "FI" ? "#f4f5f7" : "#1767ae"}
        />
        <path
          d="M0 10H30M10 0V22"
          stroke={c === "FI" ? "#1e559c" : "#f2cc45"}
          strokeWidth="4"
        />
      </>
    );
  } else if (c === "DE" || c === "NL") {
    const colors =
      c === "DE"
        ? ["#252629", "#d65253", "#e2bf61"]
        : ["#c95b65", "#f4f4f4", "#4c6fa8"];
    shapes = colors.map((fill, i) => (
      <rect
        key={fill}
        y={(i * 22) / 3}
        width="30"
        height={22 / 3 + 0.3}
        fill={fill}
      />
    ));
  } else if (c === "JP")
    shapes = (
      <>
        <rect width="30" height="22" fill="#f4f4f4" />
        <circle cx="15" cy="11" r="5.6" fill="#cb525f" />
      </>
    );
  else if (c === "US")
    shapes = (
      <>
        <rect width="30" height="22" fill="#f3e9e9" />
        {[0, 4, 8, 12, 16, 20].map((y) => (
          <rect key={y} y={y} width="30" height="2" fill="#b85c69" />
        ))}
        <rect width="13" height="12" fill="#455887" />
        {[3, 6, 9].map((y) => (
          <path key={y} d={`M3 ${y}h1M6 ${y}h1M9 ${y}h1`} stroke="#fff" />
        ))}
      </>
    );
  else if (c === "FR")
    shapes = (
      <>
        <rect width="10" height="22" fill="#4e68a1" />
        <rect x="10" width="10" height="22" fill="#f4f4f4" />
        <rect x="20" width="10" height="22" fill="#c5616a" />
      </>
    );
  else
    shapes = (
      <>
        <rect width="30" height="22" fill="#262d32" />
        <text
          x="15"
          y="15"
          textAnchor="middle"
          fill="#ddd"
          fontSize="14"
          fontFamily="sans-serif"
        >
          {c === "??" ? "AQ" : c}
        </text>
      </>
    );
  return (
    <span className="flag">
      <svg viewBox="0 0 30 22" aria-label={c} role="img">
        {shapes}
      </svg>
    </span>
  );
}

export const accents = [
  { id: "teal", name: "Бирюзовый", color: "#2dd4bf" },
  { id: "blue", name: "Голубой", color: "#68a9ff" },
  { id: "violet", name: "Лавандовый", color: "#b19aff" },
  { id: "rose", name: "Розовый", color: "#f199b5" },
  { id: "amber", name: "Янтарный", color: "#ecc17d" },
  { id: "lime", name: "Лаймовый", color: "#bbdb83" },
] as const;
