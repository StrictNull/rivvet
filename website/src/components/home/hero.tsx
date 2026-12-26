import { Link as RouterLink } from "@tanstack/react-router";
import { Plate } from "@/components/home/plate";
import { ByStrictNull } from "@/components/site/by-strictnull";
import { ButtonLink } from "@/components/ui/button";
import { CODE, STRICTNULL } from "@/lib/site";

export function Hero() {
  return (
    <section>
      <div className="mx-auto max-w-content px-gutter pt-14 pb-12 sm:pt-20 sm:pb-16">
        <ByStrictNull className="mb-stack-md" />
        <h1 className="max-w-5xl text-display-lg text-balance">Close the holes attackers already know</h1>
        <p className="mt-stack-lg max-w-reading text-body-lg text-muted-foreground">
          rivvet watches the packages your apps are built from. When one of them becomes a risk, it tells you which app has it and which version to update to.
        </p>
        <div className="mt-stack-lg flex flex-wrap items-center gap-inline-md">
          <ButtonLink size="lg" render={<RouterLink to="/guide" />}>
            Read the guide
          </ButtonLink>
          {CODE ? (
            <ButtonLink size="lg" variant="secondary" href={CODE}>
              GitHub
            </ButtonLink>
          ) : (
            <ButtonLink size="lg" variant="secondary" href={`${STRICTNULL}/blog`}>
              Follow the news
            </ButtonLink>
          )}
        </div>
        {!CODE && <p className="mt-stack-md text-body-sm text-muted-foreground">rivvet is not out yet. The app and the terminal tool will be free and open source.</p>}
      </div>
      <Plate />
    </section>
  );
}
