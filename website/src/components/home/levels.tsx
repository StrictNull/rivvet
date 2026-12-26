import { Section } from "@/components/home/section";
import { cn } from "@/lib/trueline";

const LEVELS = [
  { name: "Act now", mark: "border-danger bg-danger", when: "The package is made to do harm, or attackers already use the hole and your app ships the package.", then: "You get an alert at once." },
  { name: "Plan it", mark: "border-warning bg-warning", when: "The hole is serious, there is a fix, and your app ships the package.", then: "It is in the list, and in one summary a week." },
  { name: "Know about it", mark: "border-border-strong", when: "The package is only for development, only in a cache, or has no fix yet.", then: "It is there when you ask for it." },
];

export function Levels() {
  return (
    <Section
      id="levels"
      title="Three levels, because nobody reads a list of 465"
      text="That is how many package versions with a known issue we found in the projects on one developer’s computer. So rivvet sorts them, and always says why something is where it is."
    >
      <dl className="border-b border-border">
        {LEVELS.map(({ name, mark, when, then }) => (
          <div key={name} className="grid gap-x-gutter gap-y-2 border-t border-border py-6 md:grid-cols-12">
            <dt className="flex items-center gap-3 self-start text-title-md md:col-span-3">
              <span aria-hidden className={cn("size-4 rounded-sm border-2", mark)} />
              {name}
            </dt>
            <dd className="md:col-span-5">{when}</dd>
            <dd className="text-muted-foreground md:col-span-4">{then}</dd>
          </div>
        ))}
      </dl>
    </Section>
  );
}
