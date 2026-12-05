# Security policy

## Supported versions

Darling is pre-1.0 and moving fast. Fixes land on `main`; each release tag
(`v*.*.*`, built by the Release workflow) is supported until the next tag.

## Reporting a vulnerability

Please report privately via
[GitHub Security Advisories](https://github.com/kingjethro999/darling/security/advisories/new)
instead of opening a public issue — especially anything touching the sudo
path, the authorization sheet, or tool execution.

Never attach a real `.env`, a sudo password, or provider API keys to a report.

## Security model in one paragraph

Darling runs real commands on your machine, so the design assumes the model
can be wrong or manipulated: every tool verifies its outcome, risky actions
require your explicit approval in the HUD (denied by default after 90 s),
catastrophic commands are hard-blocked even with approval, the sudo password
lives only in memory and never reaches the AI, and every action is written to
`~/.local/share/darling/actions.log`. See `CLAUDE.md` ("Safety model").
