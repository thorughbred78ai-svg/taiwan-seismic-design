# Zenodo release draft — taiwan-seismic-design v0.1.2 (DO NOT RELEASE YET)

Status: prepared 2027-01-02. Waiting for the repository switch to be enabled at
https://zenodo.org/account/settings/github/ — releasing before that would miss
Zenodo archiving. After the switch is on, publish tag v0.1.2 with the assets
below, then record the concept/version DOI in README badge, CITATION.cff and
codemeta.json.

## Release notes (draft)

Taiwan seismic design platform: PNG architecture diagram, demo GIF, Docker/GHCR one-command run, resilience/civic-tech positioning, codemeta/CITATION/llms-full discovery metadata. Documentation and distribution release; no calculation changes. Preliminary-design reference only, licensed engineer sign-off required; cannot_judge does not mean safe.

## Assets checklist (same flow as taiwan-water-hub v1.9.1)

- [ ] release binary `taiwan-seismic-design`
- [ ] `SHA256SUMS.txt`
- [ ] cosign bundle `taiwan-seismic-design.bundle` + `cosign.pub` (key in ~/.config/cosign/, mode 600)
- [ ] tag `v0.1.2` on the version-bump commit, GitHub Release published after Zenodo switch is on
- [ ] verify Zenodo record + DOI, then badge/CITATION/codemeta commit
