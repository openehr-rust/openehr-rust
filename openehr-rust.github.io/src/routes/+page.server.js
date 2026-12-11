import { crates, specPages } from '#lib/docs.js';

export function load() {
	return {
		crates: crates.map(({ name, route, title, summary, conformance, dependency, core }) => ({
			name,
			route,
			title,
			summary,
			conformance,
			dependency,
			core
		})),
		specCount: specPages.length
	};
}
