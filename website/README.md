# The website of rivvet

It is made with [Trueline](https://github.com/StrictNull/trueline), and needs [Bun](https://bun.sh).

```
bun install
bun run dev        # http://localhost:5400
bun run build      # every page as a file, in dist/client
bun run check      # the rules of the design
bun run pictures   # draws the app again, for new pictures. Needs a Mac
```

- **The company in the pictures does not exist.** `build/demo.ts` makes it. The packages and the answers are real. `bun run pictures` prints the answers: when they change, also change `src/lib/holes.ts` and `src/components/home/terminal.tsx`.
- **There is no download yet,** and the front page and the guide say so. Change both with the first release.
