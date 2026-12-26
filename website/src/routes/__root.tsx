import { HeadContent, Outlet, Scripts, createRootRoute } from "@tanstack/react-router";
import schibsted from "@fontsource-variable/schibsted-grotesk/files/schibsted-grotesk-latin-wght-normal.woff2?url";
import { ThemeScript } from "@/components/ui/theme-switch";
import { SITE } from "@/lib/site";
import css from "../styles/app.css?url";

export const Route = createRootRoute({
  head: () => ({
    meta: [
      { charSet: "utf-8" },
      { name: "viewport", content: "width=device-width, initial-scale=1" },
      { title: "rivvet: close the holes attackers already know" },
      { name: "description", content: "rivvet watches the packages your apps are built from, and tells you when one of them becomes a risk, which app has it and what to update to." },
      { property: "og:site_name", content: "rivvet" },
      { property: "og:image", content: `${SITE}/social.png` },
      { name: "twitter:card", content: "summary_large_image" },
    ],
    links: [
      { rel: "stylesheet", href: css },
      { rel: "preload", as: "font", type: "font/woff2", href: schibsted, crossOrigin: "anonymous" },
      { rel: "icon", type: "image/svg+xml", href: "/favicon.svg" },
    ],
  }),
  component: () => (
    <html lang="en" suppressHydrationWarning>
      <head>
        <ThemeScript />
        <HeadContent />
      </head>
      <body>
        <Outlet />
        <Scripts />
      </body>
    </html>
  ),
});
