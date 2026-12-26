import { createFileRoute } from "@tanstack/react-router";
import { App } from "@/components/home/app";
import { Hero } from "@/components/home/hero";
import { Honest, Languages } from "@/components/home/honest";
import { Levels } from "@/components/home/levels";
import { Private } from "@/components/home/private";
import { Terminal } from "@/components/home/terminal";
import { Footer } from "@/components/site/footer";
import { HULL, Header } from "@/components/site/header";

export const Route = createFileRoute("/")({
  component: () => (
    <>
      <div className={HULL}>
        <Header />
      </div>
      <main id="main">
        <div className={HULL}>
          <Hero />
        </div>
        <App />
        <Levels />
        <Terminal />
        <Private />
        <Languages />
        <Honest />
      </main>
      <Footer />
    </>
  ),
});
