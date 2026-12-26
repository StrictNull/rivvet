import { Link as RouterLink } from "@tanstack/react-router";
import { Footer } from "@/components/site/footer";
import { HULL, Header } from "@/components/site/header";
import { Link } from "@/components/ui/link";

export function NotFound() {
  return (
    <>
      <div className={HULL}>
        <Header />
      </div>
      <main id="main" className="mx-auto max-w-content px-gutter py-section">
        <h1 className="text-display-md">There is a hole here</h1>
        <p className="mt-stack-md max-w-reading text-body-lg">No page has this address. It may have moved.</p>
        <p className="mt-stack-md">
          <Link render={<RouterLink to="/" />}>Go to the front page</Link>
        </p>
      </main>
      <Footer />
    </>
  );
}
