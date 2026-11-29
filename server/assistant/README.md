# Hwacha's modeling assistant

The model-scientist definition and the `mca`, `pathway-modeling`, and `tellurium`
Skills come from the SB Modeling Agent. The definition is adapted for Hwacha's
current editor model, proposal cards, and Scripts tab. The Skill folders retain
their indexes and reference files.

Claude Code and Codex can read the bundled files. HTTP chat providers receive
Skill indexes only when the optional Skill router auto-loads them. The optional
Layla router runs in its own Python environment. Set it up with
`scripts/setup-layla.sh`.
