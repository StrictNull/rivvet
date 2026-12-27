import { Section } from "@/components/home/section";

const NOW = ["npm", "pnpm", "Yarn", "Bun", "Cargo"];
const NEXT = ["C# with NuGet", "Java, Kotlin and Scala with Maven and Gradle"];
const LATER = ["Python", "PHP", "Go", "Ruby", "Dart", "Swift", "Elixir and Erlang"];

const LIMITS = [
  { name: "It only knows what is known", text: "“No known issue” means that nobody has reported one. It does not mean that the package is safe." },
  { name: "It closes one kind of door", text: "It does not stop phishing, stolen passwords or a break-in at a supplier." },
  { name: "It asks before it changes anything", text: "Your own package manager does the update, with install scripts off. If a step does not help, rivvet puts the files back." },
  { name: "It never runs what it looks at", text: "It reads files. No code from a package starts because rivvet looked at it." },
];

const Names = ({ title, names }: { title: string; names: string[] }) => (
  <div>
    <h3 className="text-title-md">{title}</h3>
    <ul className="mt-3 grid gap-1">
      {names.map((name) => (
        <li key={name}>{name}</li>
      ))}
    </ul>
  </div>
);

export function Languages() {
  return (
    <Section id="languages" title="JavaScript and Rust now, more on the way" text="The goal is every language with a public list of known holes. rivvet runs on macOS first.">
      <div className="grid gap-stack-lg border-t border-border pt-8 sm:grid-cols-3">
        <Names title="Now" names={NOW} />
        <Names title="Next" names={NEXT} />
        <Names title="Later" names={LATER} />
      </div>
    </Section>
  );
}

export function Honest() {
  return (
    <Section id="limits" title="What it does not do" text="A security tool should be clear about where it stops.">
      <dl className="grid gap-x-gutter gap-y-stack-lg pb-section sm:grid-cols-2">
        {LIMITS.map(({ name, text }) => (
          <div key={name} className="max-w-form">
            <dt className="text-heading-md">{name}</dt>
            <dd className="mt-1">{text}</dd>
          </div>
        ))}
      </dl>
    </Section>
  );
}
