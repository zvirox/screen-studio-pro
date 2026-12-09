import React from "react";
import { ArrowUpRight, ArrowDownRight } from "lucide-react";
import { LinearCard } from "./LinearCard";

export interface StatCardProps {
  title: string;
  value: string | number;
  unit?: string;
  delta?: {
    value: string | number;
    positive?: boolean;
    comparison?: string;
  };
  icon?: React.ReactNode;
  iconBgColor?: string;
  iconColor?: string;
  className?: string;
  /** ALP-style metric anatomy (DESIGN v7.5): 0–100 fill bar under the
      value. Tone uses existing meter tokens only (sky/amber/red/primary). */
  bar?: number | null;
  barTone?: "sky" | "amber" | "red" | "primary";
  /** One-line muted context under the bar (e.g. "3.9 / 11.4 GiB"). */
  sublabel?: string;
}

const BAR_TONES: Record<string, string> = {
  sky: "bg-[var(--sky)]",
  amber: "bg-[var(--amber)]",
  red: "bg-[var(--red)]",
  primary: "bg-[var(--primary)]",
};

export const StatCard: React.FC<StatCardProps> = ({
  title,
  value,
  unit,
  delta,
  icon,
  iconBgColor = "bg-[var(--primary-tint)]",
  iconColor = "text-[var(--primary-text)]",
  className = "",
  bar,
  barTone = "sky",
  sublabel,
}) => {
  return (
    <LinearCard level={1} className={`p-5 flex flex-col justify-between ${className}`}>
      {/* Top row: Title and solid precomputed Icon Chip */}
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium uppercase tracking-wider text-[var(--text-muted)] select-none">
          {title}
        </span>
        {icon && (
          <div
            className={`size-8 rounded-sm flex items-center justify-center shrink-0 ${iconBgColor} ${iconColor}`}
          >
            {icon}
          </div>
        )}
      </div>

      {/* Middle row: Big Metric + Unit */}
      <div className="mt-3 flex items-baseline gap-1.5">
        <span className="text-[28px] font-semibold tracking-tight text-[var(--text)] tabular-nums font-sans leading-none">
          {value}
        </span>
        {unit && (
          <span className="text-xs font-medium text-[var(--text-muted)] uppercase tracking-wide">
            {unit}
          </span>
        )}
      </div>

      {/* Metric bar + sublabel (ALP-style card anatomy, additive) */}
      {bar != null && (
        <div
          className="mt-3 h-1 w-full overflow-hidden rounded-xs bg-[var(--bg-track)]"
          role="meter"
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(Math.max(0, Math.min(100, bar)))}
          aria-label={`${title} level`}
        >
          <div
            className={`h-full ${BAR_TONES[barTone]}`}
            style={{ width: `${Math.max(0, Math.min(100, bar))}%` }}
          />
        </div>
      )}
      {sublabel && (
        <span className="mt-1.5 block truncate text-label text-[var(--text-muted)]">
          {sublabel}
        </span>
      )}

      {/* Bottom row: Opaque Delta Badge + Comparison */}
      {delta && (
        <div className="mt-4 flex items-center gap-2">
          <span
            className={`inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded-xs text-[11px] font-medium tabular-nums ${
              delta.positive
                ? "bg-[var(--chip-sky)] text-[var(--sky-text)]"
                : "bg-[var(--chip-red)] text-[var(--red-text)]"
            }`}
          >
            {delta.positive ? (
              <ArrowUpRight className="size-3 shrink-0" />
            ) : (
              <ArrowDownRight className="size-3 shrink-0" />
            )}
            {delta.value}
          </span>
          {delta.comparison && (
            <span className="text-xs text-[var(--text-muted)] truncate">{delta.comparison}</span>
          )}
        </div>
      )}
    </LinearCard>
  );
};
