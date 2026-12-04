import { Zap } from "lucide-react";
import type { Server } from "../lib/types";
import "../tray.css";
import { Flag } from "./Controls";

export function autoServerTitle(name: string) {
  return name.replace(/^\s*(?:⚡\uFE0F?\s*)+/u, "").trim() || "Авто";
}

export function ServerIcon({
  server,
}: {
  server: Pick<Server, "country" | "isAuto">;
}) {
  if (!server.isAuto) return <Flag country={server.country} />;
  return (
    <span className="server-auto-icon" aria-hidden="true">
      <Zap size={17} strokeWidth={2.25} />
    </span>
  );
}
