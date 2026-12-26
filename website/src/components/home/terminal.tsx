import { Link as RouterLink } from "@tanstack/react-router";
import { Section } from "@/components/home/section";
import { Link } from "@/components/ui/link";

/** The answer about webshop in build/demo.ts. */
const ANSWER = `8 package versions in 1 project

Act now: 1 package
  next: Authorization Bypass in Next.js Middleware (critical)
    Attackers use this hole, and the lock file counts the package as shipped. https://osv.dev/GHSA-f82v-jwr5-mffw
    15.2.0: update to 15.5.29, which solves 41 issues
      in ~/work/webshop

What I do not know
  The advisories are from today
  "No known issue" does not mean safe. It means that nobody has reported one`;

const COMMANDS = [
  { command: "rivvet", text: "What to do now, on the whole computer." },
  { command: "rivvet why jws", text: "Where a package comes from, and who asked for it." },
  { command: "rivvet check", text: "For your build. It fails on what cannot wait, and lets the rest through." },
];

export function Terminal() {
  return (
    <Section
      id="terminal"
      title="The same answer in the terminal and in your build"
      text={
        <>
          One small program without a runtime. The <Link render={<RouterLink to="/guide" />}>guide</Link> has all commands.
        </>
      }
    >
      <div className="grid gap-x-gutter gap-y-stack-lg lg:grid-cols-12">
        <figure className="overflow-hidden rounded-card bg-inverse text-code-md text-inverse-foreground lg:col-span-8">
          <figcaption className="px-inset-lg pt-inset-lg">$ rivvet check</figcaption>
          <pre className="p-inset-lg font-mono whitespace-pre-wrap wrap-anywhere">{ANSWER}</pre>
        </figure>
        <dl className="grid content-start gap-stack-lg lg:col-span-4">
          {COMMANDS.map(({ command, text }) => (
            <div key={command}>
              <dt className="text-code-md font-bold">{command}</dt>
              <dd className="mt-1">{text}</dd>
            </div>
          ))}
        </dl>
      </div>
    </Section>
  );
}
