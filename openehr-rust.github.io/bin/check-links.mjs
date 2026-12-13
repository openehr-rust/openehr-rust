#!/usr/bin/env node
// Fails when a built page links to something that is not there (`W-31`).
//
// Two kinds of link are checked:
//
// - **Internal** links (`/spec/01-scope/`, `#heading`): the target page must
//   have been built, and an anchor must be an id on it.
// - **Repository** links (`…/openehr-rust/blob/main/<path>`): the path must exist
//   in the monorepo. Checked only when the monorepo is next to this site, as it
//   is in openehr-rust/openehr-rust; a standalone checkout has nothing to check
//   them against, and says so rather than passing them silently.
//
// The site linked every specification page's "view source" to `spec/…` at the
// repository root rather than `openehr/spec/…`, and the `openehr` crate page to
// the repository README rather than the crate's, for as long as those pages
// existed. A link checker would have caught both on the first build.

import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const siteRoot = join(dirname(fileURLToPath(import.meta.url)), '..');
const build = join(siteRoot, 'build');
const monorepo = join(siteRoot, '..');
const haveMonorepo = existsSync(join(monorepo, 'openehr', 'README.md'));
const BLOB = 'https://github.com/openehr-rust/openehr-rust/blob/main/';

if (!existsSync(build)) {
	console.error('no build/ directory: run `pnpm run build` first');
	process.exit(1);
}

const pages = [];
const walk = (dir) => {
	for (const name of readdirSync(dir)) {
		const path = join(dir, name);
		if (statSync(path).isDirectory()) walk(path);
		else if (name.endsWith('.html')) pages.push(path);
	}
};
walk(build);

const unescape = (s) =>
	s.replace(/&amp;/g, '&').replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&lt;/g, '<').replace(/&gt;/g, '>');
const pageFor = (route) => {
	const clean = decodeURIComponent(route.split('#')[0].split('?')[0]).replace(/^\//, '');
	for (const candidate of [join(build, clean), join(build, clean, 'index.html'), join(build, `${clean}.html`)]) {
		if (existsSync(candidate) && statSync(candidate).isFile()) return candidate;
	}
	return null;
};
const ids = new Map();
const idsOf = (page) => {
	if (!ids.has(page)) {
		ids.set(page, new Set([...readFileSync(page, 'utf8').matchAll(/\bid="([^"]+)"/g)].map((m) => unescape(m[1]))));
	}
	return ids.get(page);
};

const broken = [];
let blobs = 0;
for (const page of pages) {
	const html = readFileSync(page, 'utf8');
	for (const [, raw] of html.matchAll(/href="([^"]+)"/g)) {
		const href = unescape(raw);
		const at = relative(build, page);
		if (href.startsWith(BLOB)) {
			blobs += 1;
			const path = href.slice(BLOB.length).split('#')[0];
			if (haveMonorepo && !existsSync(join(monorepo, path))) broken.push(`${at}: ${href} (no such file)`);
			continue;
		}
		if (/^[a-z][a-z0-9+.-]*:/i.test(href) || href.startsWith('//')) continue;
		const [target, anchor] = href.split('#');
		const dest = target ? pageFor(target.startsWith('/') ? target : join('/', dirname(at), target)) : page;
		if (!dest) {
			broken.push(`${at}: ${href} (no such page)`);
			continue;
		}
		if (anchor && dest.endsWith('.html') && !idsOf(dest).has(decodeURIComponent(anchor))) {
			broken.push(`${at}: ${href} (no such anchor)`);
		}
	}
}

if (broken.length) {
	console.error(`${broken.length} broken link(s):`);
	for (const line of broken) console.error(`  ${line}`);
	process.exit(1);
}
console.log(
	`${pages.length} pages: internal links and anchors resolve; ${blobs} repository links ` +
		(haveMonorepo ? 'name files that exist' : 'not checked (no monorepo beside this site)')
);
