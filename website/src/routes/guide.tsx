import { createFileRoute } from "@tanstack/react-router";
import { Footer } from "@/components/site/footer";
import { HULL, Header } from "@/components/site/header";
import Guide from "@/content/guide.mdx";
import { CODE } from "@/lib/site";

export const Route = createFileRoute("/guide")({
  head: () => ({ meta: [{ title: "Guide, rivvet" }, { name: "description", content: "How to look for known holes with rivvet, keep watching, and check every build." }] }),
  component: () => (
    <>
      <div className={HULL}>
        <Header />
      </div>
      <main id="main">
        <div className={HULL}>
          <div className="mx-auto max-w-content px-gutter py-14">
            <h1 className="text-display-md">Guide</h1>
            {!CODE && <p className="mt-stack-md max-w-reading text-body-lg text-muted-foreground">There is no download yet. This is how rivvet works today.</p>}
          </div>
        </div>
        <div className="mx-auto max-w-content px-gutter py-14">
          <div className="prose max-w-2xl">
            {/* A wide example can scroll, also with the keyboard. */}
            <Guide components={{ pre: (props) => <pre tabIndex={0} {...props} /> }} />
          </div>
        </div>
      </main>
      <Footer />
    </>
  ),
});
