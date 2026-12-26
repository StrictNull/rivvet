import { Section } from "@/components/home/section";
import { type Face, Ring } from "@/components/site/ring";
import { cn } from "@/lib/trueline";

const FACES: { face: Face; name: string; text: string }[] = [
  { face: "calm", name: "Nothing is urgent", text: "A plain ring. You can forget about it." },
  { face: "urgent", name: "Something needs you", text: "It pulses, with the number of packages beside it." },
  { face: "turning", name: "Taking the first look", text: "It turns. That takes about a minute, once." },
  { face: "off", name: "Not watching", text: "It is faint until you turn rivvet on." },
];

type ShotProps = { name: string; alt: string; title: string; text: string };

/** One picture for each theme. build/pictures.sh draws them with a company that does not exist. */
function Shot({ name, alt, title, text }: ShotProps) {
  return (
    <figure>
      {(["light", "dark"] as const).map((theme) => (
        <img
          key={theme}
          src={`/app/${name}-${theme}.png`}
          width={800}
          height={1240}
          loading="lazy"
          alt={alt}
          className={cn("h-auto w-full max-w-100 rounded-xl shadow-modal", theme === "light" ? "dark:hidden" : "hidden dark:block")}
        />
      ))}
      <figcaption className="mt-stack-lg max-w-100">
        <h3 className="text-title-md">{title}</h3>
        <p className="mt-2">{text}</p>
      </figcaption>
    </figure>
  );
}

export function App() {
  return (
    <Section id="app" title="A ring in your menu bar, and a list behind it" text="rivvet stays out of the way until something cannot wait. Then the ring pulses, and one click shows what to do.">
      <ul className="grid gap-x-gutter gap-y-6 border-y border-border py-8 sm:grid-cols-2 lg:grid-cols-4">
        {FACES.map(({ face, name, text }) => (
          <li key={name} className="flex gap-4">
            <span className="flex h-8 w-12 shrink-0 items-center gap-2">
              <Ring face={face} className="size-6 shrink-0" />
              {face === "urgent" && (
                <span aria-hidden className="text-label-lg">
                  2
                </span>
              )}
            </span>
            <div>
              <h3 className="text-heading-md">{name}</h3>
              <p className="mt-1">{text}</p>
            </div>
          </li>
        ))}
      </ul>
      <div className="mt-14 grid gap-14 md:grid-cols-2 lg:gap-gutter">
        <Shot
          name="list"
          alt="The panel of rivvet. Two packages need somebody now: debug and next. Under them are the ones to plan, such as form-data, handlebars and vite."
          title="One square for each project"
          text="Red has something to do now, amber has something to plan, and hollow has no known issue. Click a square to see only that project."
        />
        <Shot
          name="next"
          alt="The package next, unfolded. It says to update 15.2.0 to 15.5.29, which solves 41 issues, in customer-portal and webshop."
          title="One update instead of 41 warnings"
          text="You see the version to go to and the projects that need it. Copy it as a task for a colleague or an agent, or set it aside until there is something new."
        />
      </div>
    </Section>
  );
}
