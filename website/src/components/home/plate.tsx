"use client";
import { useState } from "react";
import { Button } from "@/components/ui/button";
import { HOLES, type Hole } from "@/lib/holes";
import { cn } from "@/lib/trueline";

/** Which rivets are open holes. They are among the first ones, which small screens also show. */
const PLACES = [9, 18, 24];
const RIVETS = 52;
const ON_SMALL = 28;

const box = "size-full overflow-visible";

const Rivet = ({ isNew }: { isNew?: boolean }) => (
  <svg viewBox="0 0 44 44" aria-hidden className={cn(box, isNew && "rivet-set")}>
    <circle cx="22" cy="23.5" r="13" className="fill-hull-seam" />
    <circle cx="22" cy="22" r="13" className="fill-rivet" />
    <circle cx="22" cy="22" r="8" strokeWidth="1.5" className="fill-none stroke-hull" />
  </svg>
);

const Open = ({ hole, isChosen }: { hole: Hole; isChosen: boolean }) => (
  <svg viewBox="0 0 44 44" aria-hidden className={box}>
    <circle cx="22" cy="22" r="12" className="fill-hull-seam" />
    <circle cx="22" cy="22" r="12" strokeWidth="4" className={cn("fill-none", hole.now ? "stroke-urgent" : "stroke-plan")} />
    {hole.now && <circle cx="22" cy="22" r="12" strokeWidth="4" className="ring-wave fill-none stroke-urgent" />}
    {isChosen && <circle cx="22" cy="22" r="4.5" className="fill-hull-foreground" />}
  </svg>
);

/** A piece of the hull, with a rivet for each package. Three of them are holes, and the reader can close them. */
export function Plate() {
  const [closed, setClosed] = useState<string[]>([]);
  const [chosen, setChosen] = useState(HOLES[0].name);
  const hole = HOLES.find(({ name }) => name === chosen && !closed.includes(name));

  function close(hole: Hole) {
    const all = [...closed, hole.name];
    setClosed(all);
    setChosen(HOLES.find(({ name }) => !all.includes(name))?.name ?? "");
  }
  function openAgain() {
    setClosed([]);
    setChosen(HOLES[0].name);
  }

  return (
    <div className="border-t border-hull-seam">
      <div className="mx-auto max-w-content px-gutter py-6">
        <p className="mb-stack-md">
          Each rivet is a package. Three of them have a known hole. Pick one, and close it.
        </p>
        <div role="group" aria-label="Packages with a known hole" className="grid grid-cols-7 justify-items-center gap-y-1 sm:grid-cols-13 lg:grid-cols-26">
          {Array.from({ length: RIVETS }, (_, at) => {
            const hole = HOLES[PLACES.indexOf(at)];
            const isClosed = hole && closed.includes(hole.name);
            if (!hole || isClosed)
              return (
                <span key={at} className={cn("size-11", at >= ON_SMALL && "hidden sm:block")}>
                  <Rivet isNew={isClosed} />
                </span>
              );
            return (
              <button
                key={at}
                type="button"
                aria-pressed={hole.name === chosen}
                aria-label={`${hole.name} ${hole.version}, ${hole.now ? "act now" : "plan it"}`}
                onClick={() => setChosen(hole.name)}
                className="size-11 cursor-pointer rounded-full outline-ring focus-visible:outline-focus focus-visible:outline-solid"
              >
                <Open hole={hole} isChosen={hole.name === chosen} />
              </button>
            );
          })}
        </div>
      </div>
      <div className="border-t border-hull-seam">
        <div className="mx-auto flex max-w-content flex-col items-start justify-between gap-stack-md px-gutter py-8 sm:min-h-44 sm:flex-row sm:items-center">
          <div aria-live="polite" className="max-w-form">
            {hole ? (
              <>
                <p className="text-title-md">
                  {hole.name} {hole.version}
                </p>
                <p className="mt-1">{hole.what}</p>
                <p className="mt-1 text-muted-foreground">
                  In {hole.where}. {hole.why} {hole.fix}
                </p>
              </>
            ) : (
              <>
                <p className="text-title-md">All three are closed</p>
                <p className="mt-1 text-muted-foreground">Somebody finds new holes every day, also in what was fine yesterday. That is why rivvet keeps looking.</p>
              </>
            )}
          </div>
          {hole ? (
            <Button size="lg" onClick={() => close(hole)}>
              {hole.act}
            </Button>
          ) : (
            <Button size="lg" variant="secondary" onClick={openAgain}>
              Open them again
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
