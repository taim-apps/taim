# Taim — Fork Information

This repository hosts **Taim**, a standalone distribution published by **Lytton**. Taim is a fork of the open-source project **OxideTerm**, which is released under the GNU General Public License version 3.0 only (GPL-3.0-only). This document records the fork relationship, upstream attribution, license obligations, distribution identity, and contact details so that contributors, downstream users, app store reviewers, and downstream packagers can verify the provenance of every binary and source drop published under the Taim name.

If you are an end user looking for the legal terms that govern your use of Taim, read [`LEGAL.md`](./LEGAL.md) instead. This file is the project-level fork manifest, not the user-facing terms of use.

---

## 1. Upstream project

| Field | Value |
| --- | --- |
| Project name | OxideTerm |
| Original author | AnalyseDeCircuit |
| Upstream copyright | Copyright (c) 2026 OxideTerm contributors |
| Upstream repository | <https://github.com/AnalyseDeCircuit/OxideTerm> |
| Upstream license | GNU General Public License version 3.0 only (GPL-3.0-only) |
| Upstream issue tracker | <https://github.com/AnalyseDeCircuit/OxideTerm/issues> |

Taim inherits the GPL-3.0 license from the upstream project. Every provision of GPL-3.0 applies to the Taim distribution, including the requirements to:

- Preserve all copyright notices and the GPL license text in every distributed copy (GPL §1, §4).
- Provide complete corresponding source code on request for any distributed binary (GPL §6).
- Mark or remove any modified files when redistributing (GPL §5).
- Carry the GPL license forward without imposing further restrictions (GPL §7).

The upstream project's copyright notice and license are recorded in this repository's `NOTICE` file, and every source file carries the upstream copyright header, so that the original copyright statements, third-party attributions, and license notices travel with every Taim build.

---

## 2. Fork identity

| Field | Value |
| --- | --- |
| Fork name | Taim |
| Fork maintainer / publisher | Lytton |
| Maintainer location | China |
| Fork repository (primary) | <https://gitee.com/lyttonlee/taim-app> |
| Contact email | `shinedeveloper@icloud.com` |
| License | GNU General Public License version 3.0 only (GPL-3.0-only) |

Taim is not affiliated with, endorsed by, or sponsored by the OxideTerm project or AnalyseDeCircuit. "OxideTerm" and the OxideTerm name and marks remain the property of their respective owners. "Taim" is the name under which Lytton publishes the forked distribution; the Taim name and Taim marks are not used to suggest any affiliation with the upstream project.

---

## 3. What this fork changes

The Taim distribution is a functional fork of OxideTerm. Concretely, the following changes are part of the Taim distribution as of this writing:

- **Product naming.** The user-facing product name is Taim. The macOS application bundle identifier is `cn.apple-app.taim`. Internal Rust crate names, code paths, and CLI binary names still carry the `oxideterm-` prefix because they describe the upstream project's code; renaming those would imply authorship of the underlying code rather than a fork relationship.
- **Distribution identity.** Source releases are published from the Gitee repository listed above. App store builds and notarized binaries are signed and submitted by Lytton, not by the upstream project's maintainers.
- **Localized notices.** [`LEGAL.md`](./LEGAL.md) is published by Lytton as the user-facing legal notice for the Taim distribution. The upstream project's legal documents remain available at the upstream repository listed above.
- **Operational ownership.** Lytton owns distribution, App Store metadata, support contact, and any feature additions or localizations specific to the Taim distribution. The upstream OxideTerm repository continues to own the underlying code lineage and any unrelated changes submitted upstream.

The detailed change log between upstream OxideTerm and the current Taim release is published in the release notes shipped with each Taim build. See [`crates/oxideterm-gpui-app/Cargo.toml`](./crates/oxideterm-gpui-app/Cargo.toml) for the current bundle identifier and product name, and see the top-level `README.md` for the user-visible fork notice.

---

## 4. License obligations for downstream redistributors

If you redistribute Taim, whether as a binary, a packaged installer, an App Store build, a container image, or a derivative source tree, you must:

1. **Carry the GPL license text** — the full `LICENSE` file from this repository, unchanged, must accompany every distribution.
2. **Preserve copyright and license notices** — every copyright header in the source files, this `FORK.md`, and the `NOTICE` file must remain in place and visible to recipients.
3. **Provide the complete corresponding source** — including any modifications Lytton has applied on top of upstream OxideTerm. The Gitee repository linked above is the canonical source; mirror it or publish an equivalent bundle so that downstream users can obtain the source for any binary you distribute.
4. **Mark modifications** — any source file that Lytton has modified on top of upstream must remain identifiable as a Taim-side change. Diff commits and the release notes describe these changes.
5. **No additional restrictions** — you may not impose further restrictions on the recipients' rights under GPL-3.0. In particular, you may not relicense Taim or any substantial portion of it under terms more restrictive than GPL-3.0.
6. **Patent grant** — each contributor's contribution is distributed under GPL-3.0, including the implicit patent grant in GPL §11.

These obligations are not a restatement of GPL-3.0; they are a checklist of the parts that most often come up in App Store review, package review, and downstream redistribution audits. The authoritative source is the `LICENSE` file and the GPL-3.0 text itself.

---

## 5. Reporting issues

- **Taim-specific bugs, packaging issues, and distribution problems** — open an issue in the Gitee repository linked above, or contact `shinedeveloper@icloud.com`. Lytton owns triage for the Taim distribution.
- **Upstream OxideTerm bugs that reproduce on unmodified OxideTerm** — please file them upstream at <https://github.com/AnalyseDeCircuit/OxideTerm/issues> so the OxideTerm maintainers see them. If the same bug is reproducible on Taim after stripping Taim-specific changes, link the two issues so the triage history carries across both repos.

---

## 6. Trademarks

"OxideTerm" and any associated logos or marks are the property of the OxideTerm contributors. "Taim" and any Taim-specific logos or marks are the property of Lytton. Nothing in this repository grants any party the right to use either name or set of marks in a way that suggests endorsement, sponsorship, or affiliation beyond the rights granted by GPL-3.0 for the underlying source code.

---

## 7. Document history

| Date | Change |
| --- | --- |
| 2026-09-17 | Initial fork manifest published alongside the first Taim distribution under bundle identifier `cn.apple-app.taim`. |
