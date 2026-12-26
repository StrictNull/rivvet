/**
 * Makes a company that does not exist, for the pictures and the examples on the website: `bun build/demo.ts <folder>`.
 * The packages and versions are real, so rivvet's answers about them are too.
 */
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const folder = process.argv[2];
if (!folder) throw new Error("Which folder?");

type Versions = Record<string, string>;
type Project = { uses: Versions; brings?: Versions; tools?: Versions };

const react: Versions = { react: "19.1.0", "react-dom": "19.1.0" };
const tools: Versions = { typescript: "5.9.2" };
const next: Versions = { "styled-jsx": "5.1.6", scheduler: "0.26.0", "client-only": "0.0.1" };
const express: Versions = { cookie: "0.7.1", "content-type": "1.0.5", ms: "2.1.3" };

const PROJECTS: Record<string, Project> = {
  webshop: { uses: { next: "15.2.0", stripe: "18.5.0", ...react }, brings: next, tools },
  "customer-portal": { uses: { next: "15.2.0", jsonwebtoken: "8.5.1", ...react }, brings: { ...next, jws: "3.2.2" }, tools },
  newsletter: { uses: { handlebars: "4.7.8", debug: "4.4.2" }, brings: { ms: "2.1.3" }, tools },
  booking: { uses: { express: "4.21.2", axios: "1.7.2" }, brings: { ...express, "form-data": "4.0.0" }, tools },
  admin: { uses: { lodash: "4.17.20", ...react }, brings: { scheduler: "0.26.0" }, tools: { ...tools, vite: "6.2.0" } },
  website: { uses: react, brings: { scheduler: "0.26.0" }, tools },
  "status-page": { uses: react, brings: { scheduler: "0.26.0" }, tools },
  reports: { uses: { clsx: "2.1.1" }, tools },
  calendar: { uses: { clsx: "2.1.1", ...react }, brings: { scheduler: "0.26.0" }, tools },
  "sign-up": { uses: { clsx: "2.1.1", ...react }, brings: { scheduler: "0.26.0" }, tools },
  search: { uses: { clsx: "2.1.1" }, tools },
};

/** Who asks for the packages that a project does not ask for itself. */
const ASKS: Record<string, string[]> = {
  next: ["styled-jsx"],
  "styled-jsx": ["client-only"],
  "react-dom": ["scheduler"],
  jsonwebtoken: ["jws"],
  debug: ["ms"],
  express: ["cookie", "content-type"],
  axios: ["form-data"],
};

const save = (project: string, file: string, text: string) => {
  mkdirSync(join(folder, project), { recursive: true });
  writeFileSync(join(folder, project, file), text);
};

for (const [name, { uses, brings = {}, tools = {} }] of Object.entries(PROJECTS)) {
  const all = { ...uses, ...brings, ...tools };
  const about = { name, version: "1.0.0", dependencies: uses, devDependencies: tools };
  const packages: Record<string, object> = { "": about };
  for (const [name, version] of Object.entries(all).sort()) {
    const asks = (ASKS[name] ?? []).filter((other) => other in all);
    packages[`node_modules/${name}`] = {
      version,
      resolved: `https://registry.npmjs.org/${name}/-/${name}-${version}.tgz`,
      ...(name in tools && { dev: true }),
      ...(asks.length && { dependencies: Object.fromEntries(asks.map((other) => [other, `^${all[other]}`])) }),
    };
  }
  save(name, "package.json", JSON.stringify(about, null, 2));
  save(name, "package-lock.json", JSON.stringify({ name, version: "1.0.0", lockfileVersion: 3, packages }, null, 2));
}

const CRATES: Versions = { serde: "1.0.219", openssl: "0.10.70", anyhow: "1.0.98" };
const crate = ([name, version]: string[]) =>
  `[[package]]\nname = "${name}"\nversion = "${version}"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\n`;
const own = `[[package]]\nname = "invoices"\nversion = "1.0.0"\ndependencies = [\n${Object.keys(CRATES).map((name) => ` "${name}",\n`).join("")}]\n`;
save("invoices", "Cargo.toml", '[package]\nname = "invoices"\nversion = "1.0.0"\n');
save("invoices", "Cargo.lock", `version = 4\n\n${[...Object.entries(CRATES).map(crate), own].join("\n")}`);
