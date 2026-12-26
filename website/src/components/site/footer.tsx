import { Link as RouterLink } from "@tanstack/react-router";
import { Ring } from "@/components/site/ring";
import { Link } from "@/components/ui/link";
import { CODE, STRICTNULL } from "@/lib/site";

export function Footer() {
  return (
    <footer className="border-t border-border">
      <div className="mx-auto flex max-w-content flex-wrap items-start justify-between gap-x-8 gap-y-4 px-gutter py-8">
        <div className="max-w-reading text-body-sm text-muted-foreground">
          <p className="flex items-center gap-inline-sm">
            <Ring className="size-icon-lg" />
            rivvet is made by StrictNull. This site is made with Trueline.
          </p>
          <p className="mt-2">
            The advisories come from <Link href="https://osv.dev">OSV</Link>, with the GitHub Advisory Database under CC BY 4.0, and from{" "}
            <Link href="https://www.cisa.gov/known-exploited-vulnerabilities-catalog">CISA</Link>.
          </p>
        </div>
        <ul className="flex flex-wrap gap-x-6 gap-y-1">
          <li>
            <Link variant="standalone" render={<RouterLink to="/guide" />}>
              Guide
            </Link>
          </li>
          {CODE && (
            <li>
              <Link variant="standalone" href={CODE}>
                GitHub
              </Link>
            </li>
          )}
          <li>
            <Link variant="standalone" href={STRICTNULL}>
              StrictNull
            </Link>
          </li>
        </ul>
      </div>
    </footer>
  );
}
