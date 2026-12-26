import { Link as RouterLink } from "@tanstack/react-router";
import { Ring } from "@/components/site/ring";
import { ThemeSwitch } from "@/components/ui/theme-switch";
import { STRICTNULL } from "@/lib/site";
import { cn } from "@/lib/trueline";

const item = "inline-flex min-h-target-min items-center rounded-sm text-label-lg underline-offset-4 outline-ring outline-offset-2 hover:underline focus-visible:outline-focus focus-visible:outline-solid pointer-coarse:min-h-target-touch";

export function Header() {
  return (
    <header className="border-b border-hull-seam">
      <a href="#main" className="sr-only focus:not-sr-only focus:absolute focus:z-overlay focus:bg-background focus:p-inset-sm focus:text-foreground">
        Skip to the content
      </a>
      <div className="mx-auto flex max-w-content flex-wrap items-center justify-between gap-x-6 gap-y-1 px-gutter py-4">
        <RouterLink to="/" className={cn(item, "gap-inline-sm text-title-md")}>
          <Ring className="size-6" />
          rivvet
        </RouterLink>
        <nav aria-label="Main" className="flex items-center gap-5 sm:gap-7">
          <RouterLink to="/guide" className={item}>
            Guide
          </RouterLink>
          <a href={STRICTNULL} className={item}>
            StrictNull
          </a>
          <ThemeSwitch variant="icon" />
        </nav>
      </div>
    </header>
  );
}

/** The painted top of every page. It is dark in both themes. */
export const HULL = "dark bg-hull text-hull-foreground";
