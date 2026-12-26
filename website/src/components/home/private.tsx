import { Section } from "@/components/home/section";

const FACTS = [
  { number: "0", text: "package names sent. It asks for every change in the public lists, also the ones that are not about you." },
  { number: "7 MB", text: "of memory while it watches in the background." },
  { number: "0.1%", text: "of one processor core. You will not hear the fan." },
  { number: "15 min", text: "between each time it asks for new advisories." },
];

export function Private() {
  return (
    <Section id="private" title="The lists come to you. Your list stays home." text="Which packages you use says a lot about how to get in. So rivvet fetches the public lists and compares them on your own computer.">
      <dl className="grid gap-x-gutter gap-y-stack-lg sm:grid-cols-2 lg:grid-cols-4">
        {FACTS.map(({ number, text }) => (
          <div key={number} className="flex flex-col border-t-2 border-border-strong pt-stack-md">
            <dt className="order-2 mt-2">{text}</dt>
            <dd className="text-title-lg">{number}</dd>
          </div>
        ))}
      </dl>
      <p className="mt-stack-lg max-w-reading text-body-sm text-muted-foreground">
        Measured in December 2026 on one Mac with about 15,500 folders to watch. The first time, it fetches about 230 MB of lists and keeps 40 MB of them.
      </p>
    </Section>
  );
}
