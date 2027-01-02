# Changelog

## [0.2.6](https://github.com/oldtechnologies/sifony/compare/v0.2.5...v0.2.6) (2027-01-02)


### Bug Fixes

* **release:** promote beta to master (1 commits) ([e2c3539](https://github.com/oldtechnologies/sifony/commit/e2c3539c9154651b89f1629b83f7ba58e0c83bba))
* shorten MCP description and refresh Homebrew tap before upgrade ([4a6583b](https://github.com/oldtechnologies/sifony/commit/4a6583b256ae449584ff453fcece464ce8c80c96))
* shorten MCP description and refresh Homebrew tap before upgrade ([c8cfb4e](https://github.com/oldtechnologies/sifony/commit/c8cfb4eca829d44ba06634666c9adc8b38964c1f))

## [0.2.5](https://github.com/oldtechnologies/sifony/compare/v0.2.4...v0.2.5) (2027-01-02)


### Features

* **desktop:** add 30-day subtitle under Agent overview heading ([c68e1f8](https://github.com/oldtechnologies/sifony/commit/c68e1f8a31d67e5f5fe0bbf57da793103e59d074))
* **desktop:** compact graph axis/label numbers (999 -&gt; 1K -&gt; 1M -&gt; 1B) ([faa7837](https://github.com/oldtechnologies/sifony/commit/faa7837662f979a1f257c439b237f46a5cb5865f))
* **desktop:** reorder Home columns, label Requests chart, clamp Context card ([1d65f67](https://github.com/oldtechnologies/sifony/commit/1d65f67fdecff642ea2d85ab8c2cbefe080f11f4))
* **desktop:** replace duplicate Home table with per-agent overview ([36758e2](https://github.com/oldtechnologies/sifony/commit/36758e259a00fb0c781c26b4ccd57f5f235ad103))
* **desktop:** show daily averages on Activity charts and replace Blended cost ([6b3fdb9](https://github.com/oldtechnologies/sifony/commit/6b3fdb9a66504d1f3d86d2aa3ed6354bc67ce4dc))
* **release:** promote beta to master (29 commits) ([3651e7c](https://github.com/oldtechnologies/sifony/commit/3651e7cd76bcdcb0e13255f578d42f289acc4c38))
* **usage:** add cross-agent token analytics, OpenCode, Grok, and Kilo Code ([36630d8](https://github.com/oldtechnologies/sifony/commit/36630d879c9954759320bb3a63d45868b8d246d0))
* **usage:** add cross-agent token analytics, OpenCode, Grok, and Kilo Code ([97921c9](https://github.com/oldtechnologies/sifony/commit/97921c904e5e4aa533026936f4c704446d576915))


### Bug Fixes

* **audit:** bound unterminated PEM redaction to key body lines ([85d688a](https://github.com/oldtechnologies/sifony/commit/85d688a2492ce5ea7b669d162d8b67f0db631a06))
* **audit:** handle hook overflow, atomic update flag, and config bools ([c6d4643](https://github.com/oldtechnologies/sifony/commit/c6d4643a8946c604e8f294559310af90ecac2ec6))
* **audit:** redact escaped and same-line PEM bodies ([fa4ff41](https://github.com/oldtechnologies/sifony/commit/fa4ff415f3af91713fcf01a8143d2bf9c320d1b8))
* **audit:** redact unterminated private keys and guard update submit ([12ef15a](https://github.com/oldtechnologies/sifony/commit/12ef15a0bcab7488143e88d93be6cd3390cd5487))
* **ci:** gate release auto-merge token and split release-please steps ([28d6608](https://github.com/oldtechnologies/sifony/commit/28d6608ee545669658202ab735b17aff8a6d5b9d))
* **ci:** isolate release-pr update into separate job ([c236d16](https://github.com/oldtechnologies/sifony/commit/c236d16fb9d83b3972ab09ffac4d6c180f4cca48))
* **desktop:** check executable bits, bind pip to CLI env, and catch check errors ([1ddb74d](https://github.com/oldtechnologies/sifony/commit/1ddb74db8b7afaa98b2ff2e03d5a505e92abfc4f))
* **desktop:** fix syncBadge, async Home usage load, backup desc, var_os PATH ([16870ac](https://github.com/oldtechnologies/sifony/commit/16870ac33f2dea558c2eab0582c3ca9463622310))
* **desktop:** handle PEP 668 pip retry and Antigravity IDE binary path ([dc96c37](https://github.com/oldtechnologies/sifony/commit/dc96c3761b089fbfb5bab6d4562fa13d9050f95d))
* **desktop:** make updater commands async with smooth spinners and scroll box ([96ce986](https://github.com/oldtechnologies/sifony/commit/96ce9861bb0f7d46287ad06e246bde87eac82288))
* **desktop:** O(n) UTF-8 clamp, skip unchanged save, bound chart height & ticks ([a069fe7](https://github.com/oldtechnologies/sifony/commit/a069fe7a52e2ace9aee13d3f8c493a4627c0458c))
* **desktop:** prefer h2 headings in palette jumpToSection ([79407e5](https://github.com/oldtechnologies/sifony/commit/79407e5e6d42c568cae9094f8a3f3a5d31d264ef))
* **desktop:** remove 30d usage & status label from Home overview ([0d3cddc](https://github.com/oldtechnologies/sifony/commit/0d3cddc5ba6f541b8f911c630d187f46c1a1f97b))
* **desktop:** report honest extension update status and show phase text ([33346af](https://github.com/oldtechnologies/sifony/commit/33346aff208ed7546a209594ce474659df564938))
* **desktop:** resolve pip/IDE paths and add Checking spinners in About ([f5ffe18](https://github.com/oldtechnologies/sifony/commit/f5ffe18136e1b0dec12a9fbdeadbf56de32b5765))
* **desktop:** resolve pip/IDE paths and add Checking spinners in About ([893a0d6](https://github.com/oldtechnologies/sifony/commit/893a0d68bff63987a9dde5149bda6939f659e321))
* **security:** address PR [#144](https://github.com/oldtechnologies/sifony/issues/144) CodeRabbit review findings ([f3afc95](https://github.com/oldtechnologies/sifony/commit/f3afc954523cbfc4761032162f0c202da5617eb2))
* **security:** harden core, CLI, desktop, web, adapters, clean.sh, and CI ([6464f3d](https://github.com/oldtechnologies/sifony/commit/6464f3dc536040e01f91cd7acb3f359ce2c7e7ed))
* **security:** harden core, CLI, desktop, web, adapters, clean.sh, and CI ([1ae9a39](https://github.com/oldtechnologies/sifony/commit/1ae9a39603bf6f71a92ba82cb81b097b7333fd42))
* **usage:** address CodeRabbit review findings on PR [#142](https://github.com/oldtechnologies/sifony/issues/142) ([3432a7b](https://github.com/oldtechnologies/sifony/commit/3432a7b3c4cbdf1a969f80836eea32e76069ce10))
* **web,desktop:** fix light copy icon contrast and add table subtitles ([d6ce061](https://github.com/oldtechnologies/sifony/commit/d6ce06119d9ee4b140eb425d1f9d2b70a6661abd))
* **web:** use now_secs() in atomic OTP verify update ([4d3daef](https://github.com/oldtechnologies/sifony/commit/4d3daeff0e93e103a370b566e9ff1736ad935f04))

## [0.2.4](https://github.com/oldtechnologies/sifony/compare/v0.2.3...v0.2.4) (2027-01-01)


### Features

* **release:** promote beta to master (18 commits) ([357895b](https://github.com/oldtechnologies/sifony/commit/357895bee3b463f5b7eb7ba4a136b8b146fd880b))
* **web:** add beta Worker env, D1 prod/beta split, and QA/DEV/ADMIN gate ([a79ea6d](https://github.com/oldtechnologies/sifony/commit/a79ea6d4191e84c53a74a7dfefe4b278244afa4d))
* **web:** add beta Worker env, D1 prod/beta split, and QA/DEV/ADMIN gate ([3749755](https://github.com/oldtechnologies/sifony/commit/3749755c341169992824c8f06dce4be8d1a2ff2f))
* **web:** move install card to hero, add Surfaces videos and desktop benchmarks ([c33feaa](https://github.com/oldtechnologies/sifony/commit/c33feaa742faad0ed198e272272b16e5935f2355))
* **web:** move install card to hero, add Surfaces videos and desktop benchmarks ([4aa31f1](https://github.com/oldtechnologies/sifony/commit/4aa31f1b2f3fa2f8f5ffaa64b81ca167525469af))


### Bug Fixes

* **ci:** compare old_sha in auto-update and set CodeRabbit to chill ([6316bd2](https://github.com/oldtechnologies/sifony/commit/6316bd248f48afc6e6605de2984d171df036506e))
* **ci:** route Dependabot by author, paginate PR updates, dispatch CI ([5fbdd79](https://github.com/oldtechnologies/sifony/commit/5fbdd7931a10de07b8e93e109d8b818c593cb3b3))
* **ci:** run desktop checks when git diff fails ([13037c0](https://github.com/oldtechnologies/sifony/commit/13037c00e8879e5183aae3146d52b5a1bda71089))
* **ci:** use PR_UPDATE_TOKEN for auto-merge and wait for new SHA ([cc43cca](https://github.com/oldtechnologies/sifony/commit/cc43cca28d0725217dd715fe63961fa403eed7c7))
* **ci:** widen desktop path filter to workspace manifests and workflow ([79cc538](https://github.com/oldtechnologies/sifony/commit/79cc5383b5872d83816c835e0676b700ced83958))
* **desktop:** add 24px layer to Windows icon.ico ([43f1af4](https://github.com/oldtechnologies/sifony/commit/43f1af4188229bd17992695460ca3c3e6e6f3a81))
* **desktop:** add multi-size icon.ico for Windows builds ([a4bcbfa](https://github.com/oldtechnologies/sifony/commit/a4bcbfab2ab10d815e760a3d9d967f5352a1afe2))
* **desktop:** add multi-size icon.ico for Windows builds ([a538402](https://github.com/oldtechnologies/sifony/commit/a53840265f2f462c58b7fb6811f0b7c8ef717414))
* **release:** restore simple strategy with Cargo.lock updates and demo path ([170bddf](https://github.com/oldtechnologies/sifony/commit/170bddf1ff2a56d38aa5831c03c088faff4c0ee8))
* **web,ci:** resolve beta promotion blockers and deploy guard ([9bd5376](https://github.com/oldtechnologies/sifony/commit/9bd5376d4a4c788b8026b78e92c50b94a5a87b12))
* **web,ci:** resolve beta promotion blockers and deploy guard ([7813849](https://github.com/oldtechnologies/sifony/commit/7813849344f292814a6f5f6b42c4f2c4450e0c00))

## [0.2.3](https://github.com/oldtechnologies/sifony/compare/v0.2.2...v0.2.3) (2026-12-31)


### Features

* **desktop:** add Tauri v2 app, updater, theme, and demos ([545dbe9](https://github.com/oldtechnologies/sifony/commit/545dbe95a2c509ea75008564db8795ae0b947818))
* **desktop:** add Tauri v2 app, updater, theme, and demos ([8a8d02f](https://github.com/oldtechnologies/sifony/commit/8a8d02f08e8452e3b4c2b1de2a87b5e5d71e67f8))
* **release:** promote beta to master (1 commits) ([30ee4b1](https://github.com/oldtechnologies/sifony/commit/30ee4b100405fe1ab1c737df7c8eb9d93cf23868))

## [0.2.2](https://github.com/oldtechnologies/sifony/compare/v0.2.1...v0.2.2) (2026-12-30)


### Features

* **media:** fix demo overflow, add light/dark themes, redesign social preview ([43f14d7](https://github.com/oldtechnologies/sifony/commit/43f14d79df8d217c1dd0bdc3651bbf0c4e50b6e4))
* **media:** fix demo overflow, add light/dark themes, redesign social preview ([11ec9b0](https://github.com/oldtechnologies/sifony/commit/11ec9b0a76d34a88fa8c29d842ffb4d4fbc016a4))


### Bug Fixes

* **ci,codeql:** use req_id in MCP errors and linear edge-punct strip ([ea84ebc](https://github.com/oldtechnologies/sifony/commit/ea84ebc41fca88d652b6a1c9a3c74d74e9bf5849))
* **ci,core,ext,web:** address all 8 CodeRabbit comments from PR [#107](https://github.com/oldtechnologies/sifony/issues/107) ([de99614](https://github.com/oldtechnologies/sifony/commit/de996140a5ee5d62a3000640bfb2275f89dd1bbe))
* **ci,ext:** avoid stale sync branch reuse and guard root vault mkdir ([75d29e7](https://github.com/oldtechnologies/sifony/commit/75d29e724c521cccf0de89495a2c65ce27453a0a))
* **ci:** pass --repo to gh release upload in ai-extensions job ([13f7bd8](https://github.com/oldtechnologies/sifony/commit/13f7bd877c749b1968577d54aba6e9d09719b9ba))
* **ci:** pass --repo to gh release upload when bundling AI adapters ([306a99d](https://github.com/oldtechnologies/sifony/commit/306a99d263dbc7a06b98d9e6589b615d32b0b11e))
* **core,cli,ext:** fix 14 bugs from fresh-eyes code review ([eecc819](https://github.com/oldtechnologies/sifony/commit/eecc819eb984576192048b4d2c146257c43379a1))
* **core,cli,ext:** fix 14 bugs from fresh-eyes review ([e05fcc7](https://github.com/oldtechnologies/sifony/commit/e05fcc7d9fa7b694675df9f62cab1e71caafa9de))
* **core,web,ci:** resolve 8 CodeRabbit findings from PR [#111](https://github.com/oldtechnologies/sifony/issues/111) ([43e80e9](https://github.com/oldtechnologies/sifony/commit/43e80e9e7c963eb6eedbf4b96775a402dcad5fe7))
* **core,web,ci:** resolve 8 CodeRabbit findings from PR [#111](https://github.com/oldtechnologies/sifony/issues/111) ([cb25f0e](https://github.com/oldtechnologies/sifony/commit/cb25f0ecd968c26a22ede4a71df7d931e7a9d953))
* **release:** promote beta to master (1 commits) ([f24f078](https://github.com/oldtechnologies/sifony/commit/f24f078d3157ffaf5cd5febd12e9571b4fce1528))
* **release:** promote beta to master (7 commits) ([3c8eacd](https://github.com/oldtechnologies/sifony/commit/3c8eacd0fce5dcf8497b1d14a4528aeec6dfadde))
* **security,agents,ci:** antigravity skills path, PR [#107](https://github.com/oldtechnologies/sifony/issues/107) follow-ups, and 3-unit audit fixes ([b7a1556](https://github.com/oldtechnologies/sifony/commit/b7a155610aa3e1e3b4230ef54a78b2edcb02fbc7))
* **security,agents:** fix antigravity skills path and 3-unit audit findings ([f500843](https://github.com/oldtechnologies/sifony/commit/f500843037fc54752ecf365de22c4e403c4b0d7e))
* **security,ci:** close MCP ACL/parity gaps and auto-sync master to beta ([edddf7f](https://github.com/oldtechnologies/sifony/commit/edddf7f1bb4d075b779e61d3b11f4b115e6212d6))
* **security,ci:** close MCP ACL/parity gaps and auto-sync master to beta ([c4554f2](https://github.com/oldtechnologies/sifony/commit/c4554f29dde093a045c48cbf0fa59943f4b2ba91))
* **security:** harden MCP vault ACLs, import gz cap, ignore matcher, hooks.json, and telemetry cardinality ([739ec5e](https://github.com/oldtechnologies/sifony/commit/739ec5eb82ea87c1bdc914ad71efeaf718d12032))
* **security:** harden remaining LOW findings across core, web, cli, and clean.sh ([a04bdc0](https://github.com/oldtechnologies/sifony/commit/a04bdc097977fce60ec6f866f943a1cd21617108))

## [0.2.1](https://github.com/oldtechnologies/sifony/compare/v0.2.0...v0.2.1) (2026-12-29)


### Features

* **0.1.1:** add Rust core/CLI workspace, .sifonyignore, profile.jsonl, and MCP auto-wiring ([6cb86f4](https://github.com/oldtechnologies/sifony/commit/6cb86f43689b5e2df60dca60c9deb49d2d07fc0c))
* **0.1.2:** add compact, 2s write dedup, python ignore parity, and SOLID cleanup ([8e74f2e](https://github.com/oldtechnologies/sifony/commit/8e74f2eb1b4d6abd1a280e8ff3c1439d8d49480e))
* **0.1.2:** compact, 2s write dedup, Python .sifonyignore parity, and SOLID cleanup ([6bc96b8](https://github.com/oldtechnologies/sifony/commit/6bc96b83dac829671fc9ce03ba074d2cf2fa4112))
* add Antigravity PostToolUse adapter and zero-LLM digest summary ([448eeab](https://github.com/oldtechnologies/sifony/commit/448eeab1649f7007400741c0ac22acb2e98953ae))
* add Obsidian sink support in VSCode adapter and ship sift-memory skill ([9fc58fd](https://github.com/oldtechnologies/sifony/commit/9fc58fd85c39fc066b3f66c663b7bd24688b75db))
* add project logo and VSCode extension icon ([11917c2](https://github.com/oldtechnologies/sifony/commit/11917c29ad2051db66c10a1e1db225abb9668695))
* all hosts auto-detected (Codex, Claude Code no longer opt-in); comprehensive README with architecture, troubleshooting, customization guide ([685362f](https://github.com/oldtechnologies/sifony/commit/685362f71189e505fd08326bdd725b6ecc721078))
* **channels:** add --stable and --beta release channels ([51f920b](https://github.com/oldtechnologies/sifony/commit/51f920b5d0ff9a9c542d29fd4e27060cefc14198))
* **ci,cli:** fix release-please versioning key, add docs auto-merge, audit, Windows, update cmd ([5667995](https://github.com/oldtechnologies/sifony/commit/5667995ac29d924af5d890fd0d8363d44276ff8e))
* **ci,cli:** fix release-please versioning key, add docs auto-merge, audit, Windows, update cmd ([aefdc87](https://github.com/oldtechnologies/sifony/commit/aefdc877495061c7346e073bf9f4f91f6743bb66))
* cleaner installer UI — Enter=ALL, q=Quit, boxed menu ([0f34bb7](https://github.com/oldtechnologies/sifony/commit/0f34bb774978638ef5e8030fd63b8d2ee71eb600))
* **cli:** add offline sift uninstall / clean command ([612b686](https://github.com/oldtechnologies/sifony/commit/612b686e0a97817998b7bf3f6649d4b09183a3b6))
* **cli:** add profile and compact parity in Python fallback, link skill ([3023fba](https://github.com/oldtechnologies/sifony/commit/3023fba72b6c77a99cffd6fdaa068a95925148aa))
* **cli:** add sift install subcommand with per-host flags ([4b415f5](https://github.com/oldtechnologies/sifony/commit/4b415f5eb3e810c5410b4f7a7c692e9437e86fc7))
* **cli:** add sift update command with --check and --force ([210098c](https://github.com/oldtechnologies/sifony/commit/210098c6f7dd95b50c9be39c2991d2c45b1d886d))
* **dist,docs,mcp:** shorten MCP tools, add brew/pypi/cargo publish, simplify docs ([c282b4f](https://github.com/oldtechnologies/sifony/commit/c282b4f9fda2ba3075307c2496953fcaa2c5dbe5))
* **dist,docs,mcp:** shorten MCP tools, add brew/pypi/cargo publish, simplify docs ([3048560](https://github.com/oldtechnologies/sifony/commit/304856076245e009e97219cb98bfa6956eb3e01a))
* **doctor:** check critical files and add --fix auto-repair ([88f37d0](https://github.com/oldtechnologies/sifony/commit/88f37d0095f77feba38239872ee9fe83828f8fbe))
* **hub:** add unified agent hub, list UI, backup/restore (0.2.0) ([a266f73](https://github.com/oldtechnologies/sifony/commit/a266f7339a5c8e3788df469c922963219ccb088f))
* **hub:** unified agent hub, list table UI, backup/restore (v0.2.0) ([a5cf837](https://github.com/oldtechnologies/sifony/commit/a5cf837b117ea3b0c0403df3334bf356dc839ca6))
* improved guardrail prompts + rename VSCode option ([bf95f2a](https://github.com/oldtechnologies/sifony/commit/bf95f2a566ecfd4a265a9390e95124454d3acfb1))
* **installer:** install sift CLI wrapper to ~/.local/bin/sift ([344f024](https://github.com/oldtechnologies/sifony/commit/344f02478c2906e067d6d229052b89ea46db05d5))
* **metrics:** add local metrics engine, CLI/MCP stats, and opt-in telemetry flag ([856ab80](https://github.com/oldtechnologies/sifony/commit/856ab806cdfef55abaf0e3b7855e31208ed16379))
* **metrics:** local metrics engine, CLI/MCP stats, and opt-in telemetry (0.2.1) ([b261dc9](https://github.com/oldtechnologies/sifony/commit/b261dc99e6611c18003823abfa03ea2f59cc9cd5))
* production-ready installer with auto-detection, proper error handling, and clean uninstall ([4e3245d](https://github.com/oldtechnologies/sifony/commit/4e3245d5518e399501be5a892c11b471b65a0286))
* **publish:** version-sync and bundle AI adapters for release ([a404b3f](https://github.com/oldtechnologies/sifony/commit/a404b3f18b0c21d775d68a8bfbeff95690d23956))
* **publish:** version-sync and bundle AI adapters for release ([c4dc276](https://github.com/oldtechnologies/sifony/commit/c4dc2769a2b26e158317e120ec22067b78113532))
* **site:** rename social profile links oldtechnologies -&gt; oldtecky ([3714ea5](https://github.com/oldtechnologies/sifony/commit/3714ea5657442aee77ab56f139b4004c642bc0c8))
* **site:** rename social profile links oldtechnologies -&gt; oldtecky ([3b58a94](https://github.com/oldtechnologies/sifony/commit/3b58a942681f69d0a8fa14e4b842842c73ab6af8))
* **update:** add --channel and --status flags to sift update ([56e0ace](https://github.com/oldtechnologies/sifony/commit/56e0ace96f4f7780b982a2b66f491fd22ea96fc5))
* v0.1.0 — One Memory for All Your AI Agents ([0ae5b62](https://github.com/oldtechnologies/sifony/commit/0ae5b62e4a753a6e0a0528d7c230c06ff8cb0d09))
* **versioning:** support SemVer beta pre-release ordering and document channels ([21a9c66](https://github.com/oldtechnologies/sifony/commit/21a9c66742bf7544b100da2ccdea431360c297b8))
* **vscode,ci:** wire VS Code Marketplace & Open VSX auto-publish ([c7b02b3](https://github.com/oldtechnologies/sifony/commit/c7b02b3e92dd14b10d9128e6a74382fd30258b1b))
* **web:** add Cloudflare Worker site, auth, OAuth, and admin telemet… ([3a7f6b0](https://github.com/oldtechnologies/sifony/commit/3a7f6b0d79212b171d5445bb40b35b48cabba5bf))
* **web:** add Cloudflare Worker site, auth, OAuth, and admin telemetry ([#71](https://github.com/oldtechnologies/sifony/issues/71)) ([7af7329](https://github.com/oldtechnologies/sifony/commit/7af7329d0ad15c968352e9f6600614966bfc45e3))
* **web:** block disposable email domains and add redirect regression test ([6142793](https://github.com/oldtechnologies/sifony/commit/61427932ef8dd16d0713ff8fd6fba0d2a84684d0))
* **web:** block disposable email domains and guard against immutable redirects ([bc7e195](https://github.com/oldtechnologies/sifony/commit/bc7e19562f230d67db7a3dbc9044df0f6e624ec8))
* **worker:** add Brevo email OTP verification and mutable 302 redirects ([d164d94](https://github.com/oldtechnologies/sifony/commit/d164d946ae36914fcd83d9a8b7ad438f6a7db0d4))


### Bug Fixes

* **ci:** dispatch publish.yml instead of workflow_call for PyPI OIDC ([b5a97f7](https://github.com/oldtechnologies/sifony/commit/b5a97f77ecb0d92576d2f1215c155a72e5751356))
* **ci:** dispatch publish.yml instead of workflow_call for PyPI OIDC ([e98d1ce](https://github.com/oldtechnologies/sifony/commit/e98d1ce953ef85d3d7268630ba7b2f1b4f6e8ccb))
* **ci:** format Rust code and update mock remote version in test ([404dacb](https://github.com/oldtechnologies/sifony/commit/404dacbb6cf4c23136a3c832eff37dcfff92abff))
* **ci:** grant checks:write to cargo-audit and update contributor docs ([7864e25](https://github.com/oldtechnologies/sifony/commit/7864e25a4aaff25c9bbbbb4eac123a05a974d821))
* **ci:** grant checks:write to cargo-audit job ([6c9b778](https://github.com/oldtechnologies/sifony/commit/6c9b7785b89641e158a5f051b5f0efc09c8f9b4a))
* **ci:** pass --delete-branch on auto-merge PRs ([5b9486c](https://github.com/oldtechnologies/sifony/commit/5b9486ce286981c181ddc10408f5d8607f5d8ec1))
* **ci:** pass --delete-branch on auto-merge PRs ([6741251](https://github.com/oldtechnologies/sifony/commit/67412513bf53d2b7fcf3a2418a3fbbf6d5b8caac))
* **ci:** pass release-please extra-files as multiline string ([73321c6](https://github.com/oldtechnologies/sifony/commit/73321c64f20f412b58a91907a7716a827548d6f9))
* **ci:** pass release-please extra-files as multiline string ([d856158](https://github.com/oldtechnologies/sifony/commit/d8561584d1b5f06913f27569c7743dea3168d06c))
* **ci:** pin python-38-compat job to ubuntu-24.04 ([7c21685](https://github.com/oldtechnologies/sifony/commit/7c2168590b156ec3282d71a44ff0f987d9f0eb9e))
* **ci:** quote exempt-pr-labels in stale.yml ([c131a96](https://github.com/oldtechnologies/sifony/commit/c131a96d0ad29d8ae484e32b92bef3263f00af4e))
* **ci:** quote exempt-pr-labels in stale.yml ([6b30ac4](https://github.com/oldtechnologies/sifony/commit/6b30ac40b545faa1ff927476a19baf3379f60542))
* **ci:** run mcp-registry even when pypi already has version ([7fac47a](https://github.com/oldtechnologies/sifony/commit/7fac47ace549bfb0730de53526c213030f3dd011))
* **ci:** run mcp-registry even when pypi already has version ([0afed46](https://github.com/oldtechnologies/sifony/commit/0afed46bda64bd1d0efd3fca75a73532de86b1fa))
* **ci:** use --allow-dirty instead of --locked on cargo publish ([75ec3d1](https://github.com/oldtechnologies/sifony/commit/75ec3d17725085f93042dba5e62fc42b5aa32e24))
* **ci:** use --allow-dirty instead of --locked on cargo publish ([824e4a6](https://github.com/oldtechnologies/sifony/commit/824e4a68c04fec8763179b5c7c66ee036fc019a4))
* cleaner menu — removed Enter default text and choice hint ([7bbeced](https://github.com/oldtechnologies/sifony/commit/7bbeced1b0c2562dcdbd936c7989dae40fba8b58))
* consistent box width, renamed ALL/QUIT, fixed pipe alignment ([2f7cf90](https://github.com/oldtechnologies/sifony/commit/2f7cf9093a7eb12d7d00413914fca038fa8699ff))
* **core,release:** derive VERSION from Cargo, fix compact stats/corruption, add source_ref ([c1e574b](https://github.com/oldtechnologies/sifony/commit/c1e574b983fda093c3f0751840166433327b424c))
* **deps:** resolve Dependabot alerts in uv.lock and track copilot instructions ([000075e](https://github.com/oldtechnologies/sifony/commit/000075eb7a68a455c0b0cd3dac0d6d68f65d8e28))
* **deps:** resolve Dependabot alerts in uv.lock and track copilot instructions ([1bf430b](https://github.com/oldtechnologies/sifony/commit/1bf430bf86b90f016685b06cdadf2a19ccbddcd8))
* Enhance documentation and CI workflows with new contributions and fixes ([f44db58](https://github.com/oldtechnologies/sifony/commit/f44db58a09baaea2f53a6223d1d8d633b67971d2))
* guard BASH_SOURCE[0] when piped via curl | bash ([e673ea0](https://github.com/oldtechnologies/sifony/commit/e673ea0f295a7b484fea58ef876c1637f03f8656))
* **install.sh:** remove invalid bash 5 array length default syntax ([0ba9113](https://github.com/oldtechnologies/sifony/commit/0ba9113835d65efb2eb1b2f5403e7228a4c7992a))
* macOS bash 3.2 compatibility, cleaner menu with e/q shortcuts ([3a1f891](https://github.com/oldtechnologies/sifony/commit/3a1f891f18d8ec2bdceb924ccfcb888122cb53fa))
* **mcp:** sync 6 tools across Rust/Python, improve TDQS, add glama.json ([c20d73f](https://github.com/oldtechnologies/sifony/commit/c20d73f85e27239fed184a4e82553ebdae1f1dc7))
* **mcp:** sync 6 tools across Rust/Python, improve TDQS, add glama.json ([3e79c09](https://github.com/oldtechnologies/sifony/commit/3e79c0990c1254fcf4a29cae3302399bb820ef82))
* production-ready with consistent publisher name (oldtecky), VERSION variable everywhere, hermes enable warning instead of failure ([cc64349](https://github.com/oldtechnologies/sifony/commit/cc64349c657c69fe40d8d2ece489ac182f170e5c))
* **release:** move always-bump-patch to package level and add publish source_ref ([7eb4794](https://github.com/oldtechnologies/sifony/commit/7eb479476b4eb7c1c3e2079b3bdec448ae01a5b6))
* **release:** move always-bump-patch to package level and add publish source_ref ([4dcf819](https://github.com/oldtechnologies/sifony/commit/4dcf819982e1189e4eff0333c924a53e178cce6e))
* **release:** retry gh release upload for release creation race ([c00a295](https://github.com/oldtechnologies/sifony/commit/c00a29580770767b4472a4e7caa52036be6541c8))
* **release:** retry gh release upload for release creation race ([2bc6c9b](https://github.com/oldtechnologies/sifony/commit/2bc6c9bb7753f5cd3a53885761c161461d309ed4))
* **release:** sync 0.1.2 versions, chain binary builds, and enforce rustfmt ([db235f0](https://github.com/oldtechnologies/sifony/commit/db235f0fba233f8d1da4f2b883de289303990eb3))
* **release:** sync 0.1.2 versions, chain binary builds, and enforce rustfmt ([6558dc2](https://github.com/oldtechnologies/sifony/commit/6558dc2d9f1ad89a5ad57791bd2d484b92af370a))
* **release:** upload assets with gh release upload --clobber ([cfc6f74](https://github.com/oldtechnologies/sifony/commit/cfc6f7407eb4310fb6417db713c270290692960e))
* **release:** upload assets with gh release upload --clobber ([b7879c6](https://github.com/oldtechnologies/sifony/commit/b7879c602c7a058d11c0cc89aa36a71986b36004))
* show logo and interactive /dev/tty menu when piped via curl | bash ([44fc379](https://github.com/oldtechnologies/sifony/commit/44fc379deb36428dee49c97e6e68f48328530357))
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
