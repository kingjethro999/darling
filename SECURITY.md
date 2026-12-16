# Security policy

## Supported versions

Darling is pre-1.0 and moving fast. Fixes land on `main`; each release tag
(`v*.*.*`, built by the Release workflow) is supported until the next tag.

## Reporting a vulnerability

Please report privately via
[GitHub Security Advisories](https://github.com/kingjethro999/darling/security/advisories/new)
(the repository's **Security** tab, **Report a vulnerability**) instead of opening a
public issue — especially anything touching the sudo path, the authorization sheet, or
tool execution. Describe what you found, how to reproduce it, and what an attacker could
do with it. You'll get a reply within a week, and the fix ships in a patch release with
credit to you unless you'd rather stay anonymous.

Never attach a real `.env`, a sudo password, or provider API keys to a report.

## What counts

Anything that lets someone other than the user make Darling act, or read what it holds:

- prompt injection that gets past the untrusted-content fence or the authorization sheet
  (web pages, files, app text, MCP results, skills);
- a way around the hard blocks, the sensitive-path approval or the risky-click approval;
- the sudo password leaving memory (disk, logs, argv, the AI provider);
- API keys leaving the user's key file or reaching anyone but their own provider;
- server-side request forgery through `web_search` or `read_page` (private addresses must
  be refused on every redirect);
- installers or releases that could install something other than the published files.

## Security model in one paragraph

Darling runs real commands on your machine, so the design assumes the model
can be wrong or manipulated: every tool verifies its outcome, risky actions
require your explicit approval in the HUD (denied by default after 90 s),
catastrophic commands are hard-blocked even with approval, clicks inside apps that
pay, send, delete or sign out always ask, password-manager windows are blacked out of
screenshots and never read without asking, moving the mouse stops app work at once,
the sudo password lives only in memory and
never reaches the AI, text from web pages, files, apps and MCP servers reaches the
model fenced as untrusted data, and every action is written to
`~/.local/share/darling/actions.log`. Releases publish `SHA256SUMS`, and both
installers refuse a download that doesn't match. See `CLAUDE.md` ("Safety model").
