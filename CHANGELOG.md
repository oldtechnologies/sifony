# Changelog

## [0.1.6](https://github.com/oldtechnologies/sifony/compare/v0.1.5...v0.1.6) (2026-12-28)


### Features

* **site:** rename social profile links oldtechnologies -&gt; oldtecky ([3714ea5](https://github.com/oldtechnologies/sifony/commit/3714ea5657442aee77ab56f139b4004c642bc0c8))
* **site:** rename social profile links oldtechnologies -&gt; oldtecky ([3b58a94](https://github.com/oldtechnologies/sifony/commit/3b58a942681f69d0a8fa14e4b842842c73ab6af8))

## [0.1.5](https://github.com/oldtechnologies/sifony/compare/v0.1.4...v0.1.5) (2026-12-28)


### Features

* **web:** add Cloudflare Worker site, auth, OAuth, and admin telemet… ([3a7f6b0](https://github.com/oldtechnologies/sifony/commit/3a7f6b0d79212b171d5445bb40b35b48cabba5bf))
* **web:** add Cloudflare Worker site, auth, OAuth, and admin telemetry ([#71](https://github.com/oldtechnologies/sifony/issues/71)) ([7af7329](https://github.com/oldtechnologies/sifony/commit/7af7329d0ad15c968352e9f6600614966bfc45e3))
* **web:** block disposable email domains and add redirect regression test ([6142793](https://github.com/oldtechnologies/sifony/commit/61427932ef8dd16d0713ff8fd6fba0d2a84684d0))
* **web:** block disposable email domains and guard against immutable redirects ([bc7e195](https://github.com/oldtechnologies/sifony/commit/bc7e19562f230d67db7a3dbc9044df0f6e624ec8))
* **worker:** add Brevo email OTP verification and mutable 302 redirects ([d164d94](https://github.com/oldtechnologies/sifony/commit/d164d946ae36914fcd83d9a8b7ad438f6a7db0d4))


### Bug Fixes

* **ci:** dispatch publish.yml instead of workflow_call for PyPI OIDC ([b5a97f7](https://github.com/oldtechnologies/sifony/commit/b5a97f77ecb0d92576d2f1215c155a72e5751356))
* **ci:** dispatch publish.yml instead of workflow_call for PyPI OIDC ([e98d1ce](https://github.com/oldtechnologies/sifony/commit/e98d1ce953ef85d3d7268630ba7b2f1b4f6e8ccb))
* **web:** add favicon.ico, light/dark icons, and rename to sifony-web ([322af69](https://github.com/oldtechnologies/sifony/commit/322af69fe60080915a3deefc16144dc84a3b1407))
* **web:** add favicon.ico, light/dark tab icons, and apple-touch-icon ([bb37a1c](https://github.com/oldtechnologies/sifony/commit/bb37a1c1524d4ec5948c5e8229c90112fe5e5dd1))
* **web:** add white-bg app icons, www links, and OAuth linking fixes ([8e95921](https://github.com/oldtechnologies/sifony/commit/8e959216fa82cfc5a3abeb6d6f16b4b6f9d4077a))
* **web:** align hero, split 50:50, full-width install & h1 scale ([fa2f117](https://github.com/oldtechnologies/sifony/commit/fa2f1172c37e00c34e25c53e515bb11371e8aa00))
* **web:** align hero, split 50:50, full-width install & h1 scale ([29926d3](https://github.com/oldtechnologies/sifony/commit/29926d37414eaffde910796693ee4887983a1f54))
* **web:** fix admin dashboard 500, update hero, footer, and terms ([7babf86](https://github.com/oldtechnologies/sifony/commit/7babf86443007ed3204d5bfabb4b71cb6adc9b90))
* **web:** fix admin dashboard 500, update hero, footer, and terms ([4f7d9c0](https://github.com/oldtechnologies/sifony/commit/4f7d9c0d3ca455cec12000f98cb66fd4710ce5f9))
* **web:** hero layout, white-bg app icons, www links, and OAuth linking ([161ca23](https://github.com/oldtechnologies/sifony/commit/161ca23a8a7c54c22bc5e5b2c584e831ceb294c0))
* **web:** match footer social icons and button style to Locution ([09f9951](https://github.com/oldtechnologies/sifony/commit/09f995194921a5c9bf89b51a86d0e882892f7784))
* **web:** match footer social icons and button style to Locution ([06c4826](https://github.com/oldtechnologies/sifony/commit/06c48264dea5317c6c0ee6fd195244cf932eae79))
* **worker:** require BREVO_SENDER_EMAIL env without hardcoded fallback ([6f6d59b](https://github.com/oldtechnologies/sifony/commit/6f6d59b96fb66817d1a90e770c1f40e172b14c66))

## [0.1.4](https://github.com/oldtechnologies/sifony/compare/v0.1.3...v0.1.4) (2026-12-23)


### Features

* **cli:** add profile and compact parity in Python fallback, link skill ([3023fba](https://github.com/oldtechnologies/sifony/commit/3023fba72b6c77a99cffd6fdaa068a95925148aa))


### Bug Fixes

* **ci:** grant checks:write to cargo-audit and update contributor docs ([7864e25](https://github.com/oldtechnologies/sifony/commit/7864e25a4aaff25c9bbbbb4eac123a05a974d821))
* **ci:** grant checks:write to cargo-audit job ([6c9b778](https://github.com/oldtechnologies/sifony/commit/6c9b7785b89641e158a5f051b5f0efc09c8f9b4a))
* **ci:** pass --delete-branch on auto-merge PRs ([5b9486c](https://github.com/oldtechnologies/sifony/commit/5b9486ce286981c181ddc10408f5d8607f5d8ec1))
* **ci:** pass --delete-branch on auto-merge PRs ([6741251](https://github.com/oldtechnologies/sifony/commit/67412513bf53d2b7fcf3a2418a3fbbf6d5b8caac))
* **ci:** quote exempt-pr-labels in stale.yml ([c131a96](https://github.com/oldtechnologies/sifony/commit/c131a96d0ad29d8ae484e32b92bef3263f00af4e))
* **ci:** quote exempt-pr-labels in stale.yml ([6b30ac4](https://github.com/oldtechnologies/sifony/commit/6b30ac40b545faa1ff927476a19baf3379f60542))
* **ci:** use --allow-dirty instead of --locked on cargo publish ([75ec3d1](https://github.com/oldtechnologies/sifony/commit/75ec3d17725085f93042dba5e62fc42b5aa32e24))
* **ci:** use --allow-dirty instead of --locked on cargo publish ([824e4a6](https://github.com/oldtechnologies/sifony/commit/824e4a68c04fec8763179b5c7c66ee036fc019a4))
* **mcp:** sync 6 tools across Rust/Python, improve TDQS, add glama.json ([c20d73f](https://github.com/oldtechnologies/sifony/commit/c20d73f85e27239fed184a4e82553ebdae1f1dc7))
* **mcp:** sync 6 tools across Rust/Python, improve TDQS, add glama.json ([3e79c09](https://github.com/oldtechnologies/sifony/commit/3e79c0990c1254fcf4a29cae3302399bb820ef82))
* **release:** retry gh release upload for release creation race ([c00a295](https://github.com/oldtechnologies/sifony/commit/c00a29580770767b4472a4e7caa52036be6541c8))
* **release:** retry gh release upload for release creation race ([2bc6c9b](https://github.com/oldtechnologies/sifony/commit/2bc6c9bb7753f5cd3a53885761c161461d309ed4))

## [0.1.3](https://github.com/oldtechnologies/sifony/compare/v0.1.2...v0.1.3) (2026-12-23)


### Features

* **ci,cli:** fix release-please versioning key, add docs auto-merge, audit, Windows, update cmd ([5667995](https://github.com/oldtechnologies/sifony/commit/5667995ac29d924af5d890fd0d8363d44276ff8e))
* **ci,cli:** fix release-please versioning key, add docs auto-merge, audit, Windows, update cmd ([aefdc87](https://github.com/oldtechnologies/sifony/commit/aefdc877495061c7346e073bf9f4f91f6743bb66))
* **dist,docs,mcp:** shorten MCP tools, add brew/pypi/cargo publish, simplify docs ([c282b4f](https://github.com/oldtechnologies/sifony/commit/c282b4f9fda2ba3075307c2496953fcaa2c5dbe5))
* **dist,docs,mcp:** shorten MCP tools, add brew/pypi/cargo publish, simplify docs ([3048560](https://github.com/oldtechnologies/sifony/commit/304856076245e009e97219cb98bfa6956eb3e01a))
* **vscode,ci:** wire VS Code Marketplace & Open VSX auto-publish ([c7b02b3](https://github.com/oldtechnologies/sifony/commit/c7b02b3e92dd14b10d9128e6a74382fd30258b1b))


### Bug Fixes

* **ci:** run mcp-registry even when pypi already has version ([7fac47a](https://github.com/oldtechnologies/sifony/commit/7fac47ace549bfb0730de53526c213030f3dd011))
* **ci:** run mcp-registry even when pypi already has version ([0afed46](https://github.com/oldtechnologies/sifony/commit/0afed46bda64bd1d0efd3fca75a73532de86b1fa))
* **core,release:** derive VERSION from Cargo, fix compact stats/corruption, add source_ref ([c1e574b](https://github.com/oldtechnologies/sifony/commit/c1e574b983fda093c3f0751840166433327b424c))
* **release:** move always-bump-patch to package level and add publish source_ref ([7eb4794](https://github.com/oldtechnologies/sifony/commit/7eb479476b4eb7c1c3e2079b3bdec448ae01a5b6))
* **release:** move always-bump-patch to package level and add publish source_ref ([4dcf819](https://github.com/oldtechnologies/sifony/commit/4dcf819982e1189e4eff0333c924a53e178cce6e))
* **release:** sync 0.1.2 versions, chain binary builds, and enforce rustfmt ([db235f0](https://github.com/oldtechnologies/sifony/commit/db235f0fba233f8d1da4f2b883de289303990eb3))
* **release:** sync 0.1.2 versions, chain binary builds, and enforce rustfmt ([6558dc2](https://github.com/oldtechnologies/sifony/commit/6558dc2d9f1ad89a5ad57791bd2d484b92af370a))
* **release:** upload assets with gh release upload --clobber ([cfc6f74](https://github.com/oldtechnologies/sifony/commit/cfc6f7407eb4310fb6417db713c270290692960e))
* **release:** upload assets with gh release upload --clobber ([b7879c6](https://github.com/oldtechnologies/sifony/commit/b7879c602c7a058d11c0cc89aa36a71986b36004))

## [0.1.2](https://github.com/oldtecky/sifony/compare/v0.1.1...v0.1.2) (2026-12-22)


### Features

* **0.1.2:** add compact, 2s write dedup, python ignore parity, and SOLID cleanup ([8e74f2e](https://github.com/oldtecky/sifony/commit/8e74f2eb1b4d6abd1a280e8ff3c1439d8d49480e))
* **0.1.2:** compact, 2s write dedup, Python .sifonyignore parity, and SOLID cleanup ([6bc96b8](https://github.com/oldtecky/sifony/commit/6bc96b83dac829671fc9ce03ba074d2cf2fa4112))


### Bug Fixes

* **ci:** pass release-please extra-files as multiline string ([73321c6](https://github.com/oldtecky/sifony/commit/73321c64f20f412b58a91907a7716a827548d6f9))
* **ci:** pass release-please extra-files as multiline string ([d856158](https://github.com/oldtecky/sifony/commit/d8561584d1b5f06913f27569c7743dea3168d06c))
* **ci:** pin python-38-compat job to ubuntu-24.04 ([7c21685](https://github.com/oldtecky/sifony/commit/7c2168590b156ec3282d71a44ff0f987d9f0eb9e))
* **deps:** resolve Dependabot alerts in uv.lock and track copilot instructions ([000075e](https://github.com/oldtecky/sifony/commit/000075eb7a68a455c0b0cd3dac0d6d68f65d8e28))
* **deps:** resolve Dependabot alerts in uv.lock and track copilot instructions ([1bf430b](https://github.com/oldtecky/sifony/commit/1bf430bf86b90f016685b06cdadf2a19ccbddcd8))
* Enhance documentation and CI workflows with new contributions and fixes ([f44db58](https://github.com/oldtecky/sifony/commit/f44db58a09baaea2f53a6223d1d8d633b67971d2))
