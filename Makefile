.PHONY: ci-minimum-supported-rust-version check-containers verify-containers homebrew-selftest winget-selftest github-pages publish test-benchmarks test-coverage

# Check and test on Rust N-2 (the MSRV) and N-1.
ci-minimum-supported-rust-version:
	bin/make-ci-minimum-supported-rust-version

# Static container policy and negative self-tests (W0.43).
check-containers:
	python3 scripts/check-containers.py --self-test && python3 scripts/check-containers.py

# Full Podman build, offline rebuild, scan, SBOM, signing, and hardened smoke test (W0.43).
verify-containers:
	bin/verify-containers

# Homebrew formula and winget manifest generator self-tests (W0.44).
homebrew-selftest:
	sh bin/homebrew-formula-selftest

winget-selftest:
	sh bin/winget-manifest-selftest

# Publish openehr-rust.github.io from HEAD onto the GitHub Pages repository.
github-pages:
	bin/publish-website

publish: github-pages

test-benchmarks:
	bin/test-benchmarks

test-coverage:
	bin/test-coverage
