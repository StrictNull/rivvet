import type { ReactNode } from "react";

type SectionProps = { id: string; title: string; text: ReactNode; children: ReactNode };

export function Section({ id, title, text, children }: SectionProps) {
  return (
    <section id={id} aria-labelledby={`${id}-title`} className="mx-auto max-w-content px-gutter pt-section">
      <h2 id={`${id}-title`} className="max-w-3xl text-display-md text-balance">
        {title}
      </h2>
      <p className="mt-stack-md max-w-reading text-body-lg text-muted-foreground">{text}</p>
      <div className="mt-10">{children}</div>
    </section>
  );
}
