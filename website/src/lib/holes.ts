/** What rivvet says about the made-up company in build/demo.ts, on 26 December 2026. build/pictures.sh prints it. */
export type Hole = { name: string; version: string; now: boolean; what: string; why: string; fix: string; act: string; where: string };

export const HOLES: Hole[] = [
  {
    name: "next",
    version: "15.2.0",
    now: true,
    what: "Authorization Bypass in Next.js Middleware",
    why: "Attackers use this hole, and the lock file counts the package as shipped.",
    fix: "Update to 15.5.29, which solves 41 issues.",
    act: "Update it",
    where: "customer-portal and webshop",
  },
  {
    name: "debug",
    version: "4.4.2",
    now: true,
    what: "Malicious code in debug (npm)",
    why: "It is made to do harm.",
    fix: "Remove it, and replace the keys it could read.",
    act: "Remove it",
    where: "newsletter",
  },
  {
    name: "handlebars",
    version: "4.7.8",
    now: false,
    what: "Handlebars.js has JavaScript Injection via AST Type Confusion",
    why: "It is serious, and the lock file counts the package as shipped.",
    fix: "Update to 4.7.10, which solves 11 issues.",
    act: "Update it",
    where: "newsletter",
  },
];
