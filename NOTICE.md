# SolverOMSI notices and attribution

SolverOMSI is a modified version of openOMSI 0.3.62 (https://github.com/openOMSI-org/openOMSI, commit
38ae2eab06854922e77fe0df9e41cd733debf857), changed since December 2026: the player figures J and V,
the name, the logo, the colours and the source of updates. It is an independent project, not an official
openOMSI release. The source code of SolverOMSI is at https://github.com/SolverMods/SolverOMSI, under
AGPL-3.0-only as openOMSI's.

The letters of the SolverOMSI logo are outlines of the typeface Archivo (Copyright 2020 The Archivo Project
Authors, https://github.com/Omnibus-Type/Archivo, SIL Open Font License 1.1). The sign follows the symbol of the
Absolute Solver in the series *Murder Drones*; the series and its symbols belong to their owners.

What follows is openOMSI's own notice, unchanged.

# openOMSI notices and attribution

This file is an index of known project and third-party notices, not a replacement for their full terms or an exhaustive dependency inventory.

## Project licensing and history

The project is distributed under AGPL-3.0-only, subject to separately licensed material. The original codebase was created by usonskyyyy. The historical MIT copyright and permission notice (Copyright (c) 2026 usonskyyyy) remains in [LICENSE](LICENSE). Earlier MIT releases retain their terms. The licensing transition is recorded in [PR #2599](https://github.com/openOMSI-org/openOMSI/pull/2599). Later contributions are credited to their respective authors; see the Git history. Administrative control and intellectual property ownership are distinct.

## Community acknowledgements

Some ideas and fixes date back to public [neoOMSI](https://github.com/neoOMSI/neoOMSI) reports and pull requests that informed implementations in openOMSI. See the README acknowledgements and the rear-door boarding reference in [pax.rs](crates/omsi-sim/src/people/pax.rs). This acknowledgement does not establish direct copying or a license grant for any particular external code.

See [CONTRIBUTORS.md](CONTRIBUTORS.md) for community recognition and [dependency review](docs/DEPENDENCY_LICENSE_REVIEW.md) for outstanding release checks.

## Known third-party material

| Material | Notice or source |
| --- | --- |
| Mayconrib808 / OpenOmsi-BBS passenger adaptations | [MIT notice](docs/optional-passengers/MAYCON-LICENSE.txt) |
| Public Criisko DLSS adapter | [Historical MIT notice and provenance](docs/NVIDIA_DLSS_THIRD_PARTY_NOTICES.txt) |
| AMD FSR 1 WGSL ports | [wgpu MIT notice](crates/omsi-render/src/fsr1-LICENSE.txt) |
| AMD FidelityFX integration | [Source notices](crates/omsi-render/src/temporal/fidelityfx.rs), [frame generation](crates/omsi-render/src/temporal/framegen.rs), [SDK decision record](docs/UPSCALER_THIRD_PARTY_LICENSING.md) |
| NVIDIA Streamline integration | [Source notice](crates/omsi-render/src/temporal/streamline.rs), [frame generation](crates/omsi-render/src/temporal/dlssg.rs), [runtime scope](docs/NVIDIA_DLL_LICENSE_SCOPE.md) |
| Inter fonts | [Game](assets/fonts/Inter-LICENSE.txt), [Apple](apple/Resources/Fonts/Inter-LICENSE.txt), [launcher](launcher/ui/fonts/Inter-LICENSE.txt), [website](https://github.com/openOMSI-org/openOMSI-Website/blob/main/static/fonts/Inter-LICENSE.txt) |
| Google Material Symbols | [Apache-2.0 notice](assets/icons/material/LICENSE.txt) |
| Patched GLib | [License](launcher/patches/glib/LICENSE), [copyright](launcher/patches/glib/COPYRIGHT), [patch provenance](launcher/patches/README.md) |
| HTM | [Apache-2.0 license](launcher/ui/vendor/htm-LICENSE.txt) |
| jpeg-encoder | This software is based in part on the work of the Independent JPEG Group. |

Vendor binaries retain their own terms. The applicable pinned SDK licenses, allowlists and packaging configuration must be checked for each release. This index does not grant a linking exception or establish compatibility with proprietary runtimes.

## Distribution checklist

Before publishing, verify the exact shipped components, their full required notices, the applicable AGPL corresponding-source delivery mechanism, and the remote source offer where section 13 applies. Inspect the final archives, installers, application bundles, APKs and container images rather than assuming that source-tree notices are included. Preserve original notices verbatim. Review dependency licenses and asset provenance separately.

For project identity and branding, see [TRADEMARKS.md](TRADEMARKS.md). For administration, see [GOVERNANCE.md](GOVERNANCE.md).
