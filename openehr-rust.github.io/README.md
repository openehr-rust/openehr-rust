# openehr-rust.github.io

The website for [openehr-rust](https://github.com/openehr-rust) —
<https://openehr-rust.github.io>.

Built with [SvelteKit](https://svelte.dev/docs/kit) and the
[Lily Design System](https://github.com/LilyDesignSystem), prerendered to
static files by `@sveltejs/adapter-static`, and published by GitHub Pages.

## What this repository is, and is not

It is a **renderer**. The crates are the source of truth: every page on the
site is a Markdown file copied verbatim from
[openehr-rust](https://github.com/openehr-rust/openehr-rust), the one
monorepo that holds all twenty-two crates, so a page here and the README a
reader sees on GitHub are the same document. No page content is written in
this repository.

That means a documentation fix belongs upstream, in the crate — not here. Edit
the crate, then re-run `pnpm run sync`.

## Content

`bin/sync-content.mjs` vendors Markdown into `content/`, which is committed so
the site builds standalone in CI without checking out the crate repository.

| Site | Source |
| --- | --- |
| `/crates/openehr/` | `openehr/README.md` |
| `/crates/<engine>/` | `<engine>/README.md` |
| `/crates/openehr-store/conformance/` | `openehr-store/spec/conformance.md` |
| `/spec/`, `/spec/<page>/` | `openehr/spec/*.md` |
| `/changelog/` | `CHANGELOG.md` |

Every path above is relative to the monorepo root: `openehr`, `openehr-store`,
and the six `openehr-<engine>` crates are sibling directories there, this site
included, one level down. (An earlier version of this file assumed a
two-repository split — a standalone `openehr` plus a separate
`openehr-databases` monorepo for everything else — that never existed here;
neither repository does. `bin/sync-content.mjs`'s own header has the
consequence that had, in the code it was found against.)

The overview at `/` and the crate list at `/crates/` are the two pages written
here rather than synced, because no upstream file corresponds to them.

```sh
pnpm run sync        # re-vendor crate Markdown into content/
```

The source defaults to the sibling checkout `../..` — this site's own parent
directory, i.e. the monorepo root — and is overridable:

```sh
OPENEHR_RUST=/path/to/openehr-rust pnpm run sync
```

`llms.txt`/`llms.json` (the monorepo root's own, per
`spec/llms-json-and-llms-txt/`) get the same treatment, one script further:
`bin/sync-llms.mjs` reads them, rewrites each entry that this site actually
publishes a page for into a site URL via `src/lib/paths.js`'s `routeFor` —
the same translation the vendored Markdown's own links already go through —
and leaves everything else (most of the repository: root documents,
`agents/`, the skill folders, anything under `spec/` this site does not
render) pointing at GitHub, same as `paths.js` does for those.

```sh
pnpm run sync:llms   # re-vendor llms.txt/llms.json into static/, rewritten for this domain
```

Links inside the vendored Markdown are written for the crate directory
layouts, which this site flattens. `src/lib/paths.js` translates them: a link
to a page the site publishes becomes a site route, and a link to anything else
— a licence, an example, a spec file not carried here — becomes a link to that
file on GitHub. A relative path is never left to resolve against a site URL,
where it would mean nothing.

## Design system

`bin/sync-lily.mjs` vendors the Lily components, helpers, and themes the site
uses, and records the source commit in `src/lib/lily/VENDOR.md`. Those files
are copies: change them upstream in Lily, then re-run the sync. The one file it
writes rather than copies is `src/lib/lily/headless.js`: Lily's pickers import
`IconButton` and `Listbox` from the npm package `@lilydesignsystem/svelte-headless`,
and `vite.config.js` points that name at the vendored copies instead of adding
the package as a dependency.

```sh
pnpm run sync:lily                        # from ~/git/lilydesignsystem/lily-design-system
LILY=/path/to/lily-design-system pnpm run sync:lily
```

Six themes ship in `static/themes/`: light, dark, Nord, Dracula, Emerald, and
Night. The theme and text-size pickers persist to `localStorage` and the theme
follows the system preference until a reader chooses one.

## Develop

```sh
pnpm install --frozen-lockfile
pnpm run dev        # http://localhost:5173
pnpm run build      # prerender to build/
pnpm run preview    # serve build/ as GitHub Pages will
```

## Deploy

From the parent monorepo run `make publish` to sync the committed website
tree to this repository. `bin/publish-website` preserves the published history.

`.github/workflows/deploy.yml` builds on every push to `main` and publishes
`build/` to GitHub Pages. In the repository settings, **Pages → Build and
deployment → Source** must be set to **GitHub Actions**.

Two details make GitHub Pages work, and both are load-bearing:

- `static/.nojekyll` stops GitHub running Jekyll over the output, which would
  otherwise drop the `_app/` directory.
- `paths.base` stays empty because the repository is named after the
  organization and is served from the root. A project-pages repository would
  need `paths: { base: process.env.BASE_PATH }` instead.

## Licence

The site code is MIT OR Apache-2.0, matching the crates. The vendored Lily
files are MIT, from the Lily Design System.

openEHR specifications are published by the
[openEHR Foundation](https://openehr.org/) under CC-BY-SA. These crates are an
independent implementation and are not endorsed by or affiliated with the
openEHR Foundation.
