import { cn } from "@/lib/trueline";

export type Face = "calm" | "urgent" | "turning" | "off";

/** The icon of rivvet: a rivet, seen from above. It has the same faces as in the menu bar. */
export function Ring({ face = "calm", wave = "stroke-danger", className }: { face?: Face; wave?: string; className?: string }) {
  return (
    <svg viewBox="7 7 30 30" aria-hidden className={cn("overflow-visible fill-none stroke-current", className)}>
      {face === "turning" ? (
        <>
          <circle cx="22" cy="22" r="12" strokeWidth="5" className="opacity-25" />
          <circle cx="22" cy="22" r="12" strokeWidth="5" strokeDasharray="42 100" className="ring-turn" />
        </>
      ) : (
        <circle cx="22" cy="22" r="12" strokeWidth="5" className={cn(face === "off" && "opacity-40")} />
      )}
      {face === "urgent" && (
        <>
          <circle cx="22" cy="22" r="5" stroke="none" className="fill-current" />
          <circle cx="22" cy="22" r="12" strokeWidth="5" className={cn("ring-wave", wave)} />
        </>
      )}
    </svg>
  );
}
