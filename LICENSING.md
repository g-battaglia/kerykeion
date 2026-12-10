# Licensing

Kerykeion is **dual-licensed**: it is available under AGPL-3.0 or a separate
commercial agreement with the copyright holder. This document summarizes the
available options; the applicable license agreement governs your use.

## 1. Open source — AGPL-3.0

The default license is the [GNU Affero General Public License v3](LICENSE)
(AGPL-3.0). It is free for any use — including commercial use — as long as you
comply with its terms, most notably: if you distribute the software, or make a
modified version available to users over a network, you must make the
corresponding source code available under the AGPL.

The packages published on PyPI are AGPL-3.0.

## 2. Commercial license

Organizations that cannot or do not want to comply with the AGPL — for example,
embedding Kerykeion in a closed-source product, or running a SaaS without source
disclosure — can obtain a commercial license from the copyright holder instead.
See [COMMERCIAL-LICENSE.md](COMMERCIAL-LICENSE.md).

- Contact: Giacomo Battaglia — <kerykeion.astrology@gmail.com>

## How the dual license works

- Giacomo Battaglia is the copyright holder of Kerykeion. External contributions
  are assigned to the maintainer under the CLA (see [CONTRIBUTING.md](CONTRIBUTING.md)),
  which is what enables the dual grant.
- **Scope of the commercial grant.** The commercial license applies to the state
  of the code at an identified reference tag/commit of this repository — not to
  the Git history, and not to previously published AGPL releases.
- **Past AGPL releases stay AGPL.** Versions already published under AGPL-3.0
  remain available under AGPL-3.0; those grants are irrevocable. This is the
  standard dual-license model (cf. Qt, MySQL): old releases stay open, while the
  current and future code may additionally be offered commercially.
- **Bundled assets.** The chart glyphs bundled in the package are public-domain
  (Symbola), SIL OFL 1.1 (Noto Sans Symbols 2), or clean-room originals; see
  [NOTICE](NOTICE). The OFL components require their notice to travel with any
  distribution, including the commercial edition.
- **Runtime backend.** The default ephemeris backend, `libephemeris`, is licensed
  **AGPL-3.0-only** and is authored by the same maintainer. Both the AGPL edition
  and the commercial edition may use it; the commercial grant for Kerykeion
  includes a commercial license for `libephemeris` as well (see
  [COMMERCIAL-LICENSE.md](COMMERCIAL-LICENSE.md)). The optional Swiss
  Ephemeris backend (`pyswisseph`) is never used on the default path. It is not
  covered by the Kerykeion commercial agreement and requires a separate license
  from Astrodienst AG for closed-source use.

## Hosted Astrologer API

Calling the hosted [Astrologer API on RapidAPI](https://rapidapi.com/gbattaglia/api/astrologer/pricing)
is an alternative to integrating or self-hosting Kerykeion. API access is
subject to the hosted service's terms. The hosted API uses `libephemeris`;
customers do not need a Swiss Ephemeris license to call it. The hosted versions v3, v4, v5, v6 and v6.1 use independent LibEphemeris with NASA-grade planetary and lunar data directly based on NASA/JPL ephemerides. See [the hosted API licensing FAQ](https://kerykeion.net/astrologer-api/licensing).

## Commercial delivery

A commercial recipient receives a snapshot of the tree at the reference tag
(e.g. via `git archive` of the tag, **without** the `.git` history). Note that
the public repository is mirrored on both GitHub and GitLab.

## Contributions

External contributions are accepted only under the CLA in
[CONTRIBUTING.md](CONTRIBUTING.md), which assigns copyright to the maintainer so
the contribution can be distributed under **both** grants.
