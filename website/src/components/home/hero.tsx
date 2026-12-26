import { Link as RouterLink } from "@tanstack/react-router";
import { Plate } from "@/components/home/plate";
import { ByStrictNull } from "@/components/site/by-strictnull";
import { ButtonLink } from "@/components/ui/button";
import { CODE } from "@/lib/site";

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
          <ButtonLink size="lg" variant="secondary" href={CODE}>
            GitHub
          </ButtonLink>
        </div>
        <p className="mt-stack-md max-w-reading text-body-sm text-muted-foreground">Free and open source. There is no download yet, so for now you build it from the code.</p>
      </div>
      <Plate />
    </section>
  );
}
