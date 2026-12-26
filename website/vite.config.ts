import { fileURLToPath } from "node:url";
import mdx from "@mdx-js/rollup";
import tailwindcss from "@tailwindcss/vite";
import { tanstackStart } from "@tanstack/react-start/plugin/vite";
import react from "@vitejs/plugin-react";
import rehypeSlug from "rehype-slug";
import remarkFrontmatter from "remark-frontmatter";
import remarkGfm from "remark-gfm";
import remarkMdxFrontmatter from "remark-mdx-frontmatter";
import { defineConfig } from "vite";

const path = (to: string) => fileURLToPath(new URL(to, import.meta.url));

export default defineConfig({
  // The pages are written by asking this server. On Linux "localhost" can be another address than the one it listens on.
  preview: { host: "127.0.0.1" },
  resolve: { alias: { "@/design": path("./design"), "@": path("./src") } },
  plugins: [
    { enforce: "pre", ...mdx({ remarkPlugins: [remarkGfm, remarkFrontmatter, remarkMdxFrontmatter], rehypePlugins: [rehypeSlug] }) },
    tailwindcss(),
    // Every page becomes a file, so the site can be hosted anywhere.
    tanstackStart({ prerender: { enabled: true, crawlLinks: true, autoSubfolderIndex: true } }),
    // Has to come after tanstackStart().
    react({ include: /\.(mdx|tsx?)$/ }),
  ],
});
