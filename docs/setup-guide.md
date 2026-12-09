# Setup guide

Step by step from a fresh clone to a working Cockpit. The easy way is the setup assistant: the page "Setup" (German
"Einrichten") walks through the container, the ticket source (Jira, GitHub Projects or OpenProject), the steps of that source, GitHub,
model access and live updates. It writes client IDs, the Jira site and the endpoint into `config/config.toml` and keys
into `config/.env`. The terminal route leads to the same result (see [configuration.md](configuration.md)); both can be
mixed. The UI follows the browser language; this guide names the English labels.

Without setup the workspace stays empty. As soon as **a source is configured and its key is set**, the backend syncs; a
source without configuration or key stays off. Every step can be skipped.

## 1. Start Cockpit

Install the programs from the [README](../README.md#prerequisites), then run `scripts/start.sh --open` or double-click
`start-cockpit.command` (first time: right-click › "Open" › "Open"). It builds the app (5–15 minutes the first time), starts
the server on `http://127.0.0.1:8787`, opens the browser and shows errors in plain language. Close the window to quit.
`--release` builds the server as a release build. Without the script:

```bash
(cd apps/cockpit && trunk build) && cargo run -p cockpit-server
```

To run the ready-made image instead, see [container.md](container.md).

## 2. What only you can do

These steps cannot be automated; the assistant walks you through each one:

- **Atlassian account and API token.** You need access to your Jira site. The easy way is an **API token**: create it
  yourself at [id.atlassian.com](https://id.atlassian.com/manage-profile/security/api-tokens) ("Create API token", pick a
  name and an expiry date, copy) and enter site, email and token in the assistant. Only if you prefer signing in in the
  browser, create your own OAuth app in the [Atlassian developer console](https://developer.atlassian.com/console/myapps/)
  (the second way in the Jira step, "OAuth"). Every person creates their **own** app because the client secret cannot be
  shared.
- **GitHub token or App.** The easy way is a fine-grained personal access token (rights below). Only if you prefer signing
  in in the browser, create your own GitHub App in your account (or organisation) and install it on the repos: your own
  app, your own secret.
- **Access to a model.** Either an Anthropic API key (direct), or the address and key of a proxy such as LiteLLM that your
  team runs. Without access Cockpit keeps working, but the agent does not.
- **Container runtime:** install and start it (see the [README](../README.md#prerequisites)); only the agent needs it.

Keys (client secrets, tokens, the key of the model endpoint) are typed or pasted into the password fields of the assistant.
They go only to the server on your computer, which stores them in `config/.env`; never in browser storage, never in a
tracked file. In a terminal use `token set` (see [Credentials](configuration.md#credentials-the-env-file)).

## The setup assistant

The page "Setup" (`#/setup`) is a guided assistant with a progress indicator. It appears by itself on first start when
nothing is set up (once per browser; the browser remembers only this hint) and is always reachable via "Setup" in the
"More" menu of the navigation. Every step can be skipped. The summary at the end says in plain language what works (check
mark), what is open and what to verify, with "View" leading to the right step. The current step is part of the address, so
a reload keeps it and the back button walks through the steps; `#/setup` alone opens the first step that is not done yet
(or the summary). Error messages never ask you to run terminal commands: they name the step and field and link to that
step.

| Step | Address | What it does |
|------|---------|--------------|
| Container | `#/setup/container` | detects Docker or Podman; if neither exists it explains what a container is and points to Rancher Desktop (engine "dockerd (moby)") or Podman; "Check again" asks again; builds the agent image |
| Tickets | `#/setup/source` | choice of the ticket source, see below |
| Jira | `#/setup/jira` | site, sign-in method, projects |
| OpenProject | `#/setup/openproject` | address, API key, projects, connection check |
| GitHub | `#/setup/github` | token or GitHub App, repo list, connection check |
| GitHub Projects | `#/setup/projects` | pick or create a project, field mapping, rights check |
| Model | `#/setup/model` | provider, endpoint address, model, key and connection test |
| Live | `#/setup/live` | optional webhooks |
| Done | `#/setup/done` | the summary and the state of every source |

Inputs are validated like at server start; an invalid value leaves `config.toml` unchanged and the answer names the
reason. Changes take effect without restart (only the sync interval and the port wait). Secret fields send the value once
over loopback to the server, which stores it in `config/.env` (guarantees: [security.md](security.md)).

## Where your tickets come from

Early in the assistant (step "Tickets", right after "Container") you choose the ticket source: **Jira**, **GitHub
Projects** or **OpenProject**. Exactly one is active. The choice is saved at once as `[tickets] provider` (`"jira"`, `"github_projects"` or `"openproject"`;
without it Jira is the source). Under the choice the step lists what Cockpit can do with the provider (sprints, labels,
project fields and so on), as the provider's capabilities say. The assistant then walks only through the steps of that
choice:

| Choice | Steps after "Tickets" |
|--------|-----------------------|
| Jira | Jira (site, sign-in method, projects) › GitHub › Model › Live |
| GitHub Projects | GitHub › GitHub Projects (pick or create a project, field mapping, rights check) › Model › Live |
| OpenProject | OpenProject (address, API key, projects, connection check) › GitHub › Model › Live |

GitHub itself (the connection for pull requests) is its own step either way. The summary at the end and the progress bar
show only the steps of the chosen source. You can change the choice at any time: open the last step and press "View" on the
line "Tickets from", or click "Tickets" in the progress bar. The credentials and projects of the other source stay stored,
but its tickets leave Cockpit with the next sync, together with what you marked on them as read or snoozed. Nothing changes
at Jira, OpenProject or GitHub.

## Jira

**API token (three entries).** Under Setup › "Jira" enter (1) the address of your Jira site (`acme.atlassian.net`; a pasted
address with `https://` and a path is understood), (2) the email of your Atlassian account, (3) the token. "Open token
page" opens `https://id.atlassian.com/manage-profile/security/api-tokens` in a new tab: create a token, pick a name and
expiry, copy and paste it into the password field. The token goes to `PUT /api/secrets/jira` (into `config/.env`), site and
email to `PUT /api/config` (into `config.toml`). "Check connection" (`POST /api/jira/check`, read only:
`GET /rest/api/3/myself`) then tests whether "Jira answers and knows you" and otherwise names the cause in plain language
(wrong address, token rejected, no permission, unreachable). Afterwards the assistant suggests the Jira projects to choose
from (or "All projects"), like the "Jira project" drop-down in the inbox's filter dialog. The summary shows whether the
sign-in is "with API token" or through Atlassian (OAuth, with the site); "Renew token" returns to the step and "Disconnect"
deletes the token from `config/.env` (`DELETE /api/secrets/jira`).

**Security.** The token has the rights of your Atlassian account. As long as Cockpit should only read, use an account or
role without write permissions; a short expiry limits the damage. The token lives only in `config/.env` and never in
browser storage, URL, database, `config.toml` or log.

**Projects and sprints.** The Jira projects you pick here, and the sprint view of the inbox's filter dialog, decide what the
sync fetches (queries: [configuration.md](configuration.md#jira)).

**Terminal route.** Set `[jira] site` and `email` in `config/config.toml` and the token with `token set jira`. Pull requests
need no Jira setting: once GitHub is connected, Cockpit searches for the pull requests you wrote, are asked to review or
are involved in.

## GitHub

The token is read anew on every use, so a new token works without restart. In the assistant, the step "GitHub" has the
picker "API token" / "OAuth" (the sign-in through a GitHub App, see below).

| Service | Token | Rights |
|---------|-------|--------|
| GitHub | *fine-grained personal access token*, limited to the repos you want Cockpit to see; create it at `github.com/settings/personal-access-tokens/new` (start with test repos). The assistant never asks for a classic token | repository permissions **Contents** (read and write: create a branch), **Pull requests** (read and write: read, create the pull request of a finished agent run, send a review, merge), **Issues** (read and write: comments), **Commit statuses** (read-only: state of the checks), **Metadata** (read-only, automatic). There is **no "Checks" permission** for a fine-grained token: GitHub offers it only to GitHub Apps. If Cockpit should only read, everything *Read-only* is enough |
| Jira | *API token* of the Atlassian account | the account needs "Browse projects", "Add comments" and "Edit issues / Transition issues" in the projects; sign-in with the email from the configuration |

**Checks with a fine-grained token.** The Checks API (`GET /repos/{repo}/commits/{sha}/check-runs`) answers `403 Resource not
accessible by personal access token`, because the permission "Checks" exists only for GitHub Apps. Cockpit then reads the
combined commit status (`GET /repos/{repo}/commits/{sha}/status`, permission *Commit statuses*): `success` is "Checks
passed", `failure` or `error` is failed, `pending` is running. A commit without any status (a repo that reports only check
runs, for example GitHub Actions) shows "Checks not visible", also when the status is denied too; the pull request itself
still loads and merging is not blocked by it. The denial is remembered per repo while the server runs, so later syncs do not
ask again; a restart or another token asks anew. Check logs, annotations and "Restart" show a plain message that this access
cannot read checks. A GitHub App sign-in sees all of it.

**Check and repo list.** Both ways end in the repo list and "Check connection" (`POST /api/github/check`: `GET /user` and
`GET /repos/{owner}/{name}` per watched repo; read only; never prints the token). The list of reachable repos (the start
dialog and the optional pickers) comes from `GET /user/repos` (token; owner, collaborator, organization member; at most
500) or from the app's installations (OAuth), and the server keeps it for 5 minutes.

**Optional section.** The step has one collapsed section, "Repo settings for the agent (optional)" (base branch, branch
pattern, PR language, `[[agent.repos]]`, see [configuration.md](configuration.md#several-repos)). It reads the list of
reachable repos (read-only `GET /api/github/repos`). Watched repos are not part of the setup: they are chosen on the
Reviews page with "Watch repos" (see [using-cockpit.md](using-cockpit.md#reviews-filter)).

Which pull requests the Reviews page shows is not set up here: it finds everything that concerns you in every repo the
credential can see, and the "Filter" button of the page narrows the list (see
[using-cockpit.md](using-cockpit.md#reviews-filter)).

## OpenProject (tickets without Jira)

Cockpit can work with the work packages of an OpenProject instance (API v3) instead of Jira. Choose "OpenProject" in the step
"Tickets"; the step "OpenProject" then appears after it. Cockpit changes a work package or creates one only when you click, and
only as far as the account of the key may.

1. **Address.** The address you open OpenProject at, with `https://` (for a test server on your own computer `http://127.0.0.1:<port>`
   or `http://localhost:<port>` also works). It is saved as `[openproject] url`.
2. **API key.** In OpenProject: your picture at the top right › "My account" › "Access tokens" › "API" › "+ API token". Paste the
   key into the field; it is stored as `OPENPROJECT_API_KEY` in `config/.env`, or with `cockpit-server token set openproject`.
   OpenProject shows a key only once. A key can be revoked in the same place at any time.
3. **Projects (optional).** Project identifiers separated by commas (`[openproject] projects`); you find an identifier in the
   address of a project. Without it Cockpit reads the open work packages of all projects the key's account can see.
4. **Check.** "Check connection" saves address and projects and calls `GET /api/v3/users/me` (`POST /api/openproject/check`;
   read only, never prints the key). A wrong address, a rejected key, a missing permission and an unreachable server are named
   as such.

| Service | Key | Rights |
|---------|-----|--------|
| OpenProject | *API key* of a user account (sent as basic auth, user `apikey`) | the account needs to be a member of the projects with a role that has "View work packages" (the versions of those projects are read with the same access) and, for each thing Cockpit writes, the right in the table below |

**Rights for writing.** Cockpit sends a change as the account of the key, so OpenProject decides. Without the right OpenProject
refuses, Cockpit shows OpenProject's own message and changes nothing on your screen. Set these in the role of the account
(Administration › Roles and permissions):

| What you do in Cockpit | Permission of the role |
|------------------------|------------------------|
| Change the status | "Edit work packages" (and a workflow that allows the move from the current status for the role; Cockpit offers only statuses the workflow allows) |
| Assign, change the priority, the title or the description | "Edit work packages" |
| Move into a version or out of it | "Edit work packages"; the version has to be open (a locked or closed version takes no more work packages) |
| Write a comment | "Add notes" (or "Edit work packages") |
| Create a work package | "Add work packages"; the type has to be active in the project |
| See who can be assigned | the persons are members of the project with a role that "Is assignable"; reading the list needs "View work packages" |

Creating also asks the project for its form (`POST …/work_packages/form`, which validates and stores nothing) to find the fields
the project requires; that needs the same right as creating. A required field of a kind Cockpit cannot fill in (a date, a user, a
list with several choices) is named in the dialog and blocks creating: create that work package in OpenProject itself.

**What is read.** Only open work packages (a status that is not "closed"), the newest 200 in all (by update time), with subject,
description (Markdown), status, priority, assignee, author, type, version, project, update time and the comments from the
activity list. A hint in the sync card says when the 200 are reached. The version of a work package is shown as its sprint in the
planning view; see [using-cockpit.md](using-cockpit.md#tickets-from-openproject).

## GitHub Projects (tickets without Jira)

Cockpit can read your tickets from the **Projects** tab of GitHub (Projects v2) instead of Jira. In the setup
assistant you choose "GitHub Projects" in the step "Tickets" (see above); the step "Jira" then disappears and the step
"GitHub Projects" (after "GitHub") appears. There pick one or more projects from the list (your own, those of your
organizations, those linked to the repos in use) or type `owner/number` (`acme/3` for `github.com/orgs/acme/projects/3`).

The Projects API exists only in GraphQL, and it needs rights that pull requests do not:

| Access | Read projects and their issues | Change projects (status, fields) | Issues |
|--------|-------------------------------|------------------------------------------|--------|
| classic personal access token | scope `read:project` | scope `project` | scope `repo` |
| fine-grained personal access token | account or organization permission **Projects: Read-only** | **Projects: Read and write** | repository permission **Issues** (Read-only to read, Read and write to comment, assign, close) |
| GitHub App (sign-in) | permission **Projects** (read) | **Projects** (write) | repository permission **Issues** |

A fine-grained token can only be given the "Projects" permission for an organization or account when its *resource owner*
is that organization or account (for an organization the owner may have to approve the token). A project that belongs to the
account of a different person cannot be read with a token of yours.

**How Cockpit finds out what is missing.** A classic token reports its scopes in the header `X-OAuth-Scopes`: the step lists
what is missing before anything fails. GitHub never tells a fine-grained token or a GitHub App what it may do, so for those
the first refusal (`FORBIDDEN`, "Resource not accessible …") names the right that the failed call needed – for example
"Projects: Read-only" – in the step "GitHub Projects" and in the notice at the top of the app. Nothing is tested against
GitHub with a write call to find out.

**What is read.** For every chosen project: the fields (single select, iteration, number, date, text), and per item the
issue (title, Markdown body, state, assignees, labels, milestone, author, comments) or the draft issue, plus the values of
the project fields. The field `Status` (or the field named under "Field for the status") becomes the ticket status; a field
named `Team` (or the one you name) feeds "My team"; `Priority`, an iteration field (`Sprint`) and a date field named `Due
date` fill priority, sprint and due date. Sub-issues, the parent and the issue type are read when the server has them. Pull
requests that GitHub connects to an issue (timeline events *connected* and *cross-referenced*, closing references) are
linked to the ticket; so are pull requests whose branch, title or body say `#123`, `owner/repo#123` or `Fixes #123`.
Comments, timeline and sub-issues are fetched only for issues that are new or changed since the last sync.

**Changing things, and creating a project.** Every change is one click and goes to GitHub first; if GitHub refuses, nothing
changes in Cockpit and the message names the missing right (for example "Projects: Read and write"). What can be changed:
the status (moves the item to the matching column), assignees, labels, comments, closing and reopening an issue, title and
text, the other project fields (single select, iteration, number, date, text, or empty), creating an issue in the project,
and converting a draft into an issue of a repo. In the step "GitHub Projects", a repo you use that has **no linked project**
shows "Create project": you choose the owner (yourself or an organization) and a title; on the click Cockpit creates a
Projects v2 project (`createProjectV2`), links it to the repo (`linkProjectV2ToRepository`) and makes sure it has a `Status`
field with Todo, In Progress, In Review and Done. It needs the write rights above (`project`, "Projects: Read and write").
Cockpit never deletes a project.

## Agent: container, image, model

The agent implements a ticket in a **container** (Claude Agent SDK, Claude Code or Codex, one container per run). One-time
setup:

1. **Start a container runtime:** Rancher Desktop with the engine "dockerd (moby)" (not "containerd") *or* Podman
   (`podman machine start`). The step "Container" shows whether it runs.
2. **Build the image:** click "Build image" there (or `POST /api/agent/image`). The build downloads packages and takes a few
   minutes; progress and errors appear below in plain text. The output is collapsed to the last five lines; the arrow at its
   top right opens the complete output (an error opens it by itself). `/api/health` reports under `agent` the state of the
   image: `image_state` is `missing`, `outdated`, `current` or `unknown` (not checkable). The image always has the same
   name, `localhost/cockpit-agent:local`; the build gives it the label `cockpit.fingerprint`, and Cockpit compares it with a
   fingerprint of the sources (see [apps/agent/README.md](../apps/agent/README.md)). A new Cockpit version therefore
   detects an outdated image by itself and asks to rebuild. A build by hand has no label and counts as outdated, so use the
   assistant. The folder `apps/agent/` is looked up next to `apps/cockpit/dist` (`[agent] dir` or `COCKPIT_AGENT_DIR`
   overrides).
3. **Provider and endpoint:** in the "Model" step choose the tool (Claude Agent SDK, Claude Code or Codex; see
   [configuration.md](configuration.md#model-provider-and-endpoint)), the endpoint (directly at the provider, your own proxy
   such as LiteLLM, a Kong AI Gateway, or another compatible endpoint), store the key (`agent-key`) and pick the model from the list that "Load
   models" fetches from the endpoint (free text as a fallback). "Test from the container" checks that a container can reach
   the endpoint. If the proxy is only reachable over a **VPN**, the container machine of Rancher Desktop or Podman may not
   know the VPN route or name; the test then says that your Mac reaches the proxy but the container does not. Connect the
   VPN first and restart Rancher Desktop or the Podman machine.
4. **Connect GitHub:** that is all the setup needs from GitHub – **no repos are assigned here**. The agent clones through
   the backend, and you choose one or several repos when you start the agent on a ticket (see
   [using-cockpit.md](using-cockpit.md#agent-runs)).

If something is not set up, no run starts; the message says in plain language what is missing and where in the assistant to
fix it.

## OAuth (alternative to tokens)

Instead of a token you sign in in the browser. Tokens and client secret live only in the backend's `config/.env`, never in
browser, repo, database or log. The Jira and GitHub steps have a picker ("API token" / "OAuth"); only the chosen way is
shown (the connected way is preselected, otherwise the token). The picker stores `auth` (see
[configuration.md](configuration.md#choosing-the-sign-in-method-auth)).

1. *Register the apps.* GitHub: a **GitHub App** (callback `http://127.0.0.1:8787/api/oauth/github/callback` – `127.0.0.1`,
   not `localhost` –, "Expire user authorization tokens" on, webhook "Active" off, Setup URL empty, repository permissions as
   in the GitHub rights table, install the app on the repos; no private key is needed). Atlassian: an **OAuth 2.0 (3LO)
   app** (callback `http://localhost:8787/api/oauth/atlassian/callback`, Jira scopes `read:jira-work`, `write:jira-work`,
   `read:jira-user`). Atlassian apps are *resource-level*: access applies only to the site you choose when you consent. With
   another port, the callback must use that port (see [container.md](container.md)).
2. *Client ID into `config.toml`* (not secret; with `[atlassian]`, `[jira]` needs neither `site` nor `email`). The assistant
   saves client ID and secret together with one "Save":

   ```toml
   [github_oauth]
   client_id = "Iv23…"

   [atlassian]
   client_id = "7dNimh…"
   # site = "acme"                  # only needed when you grant several sites (name, address or id)
   ```

3. *Client secret into `.env`* with `token set github-oauth` or `token set atlassian-oauth` (see
   [configuration.md](configuration.md#credentials-the-env-file)).
4. *Sign in.* The Jira and GitHub steps show "Sign in with Atlassian" / "Sign in with GitHub". The button opens
   `GET /api/oauth/{atlassian|github}/start` and redirects to the service (with a one-time `state` valid for 10 minutes,
   and PKCE). After consent the service calls `GET /api/oauth/{service}/callback`; the backend checks `state`, exchanges the
   `code` for tokens and redirects to `/` with a notice of success or the error. The callback is a browser navigation:
   loopback and host checks still apply, a JSON content type is not required.
   - *Atlassian:* the backend then queries `accessible-resources`. Exactly one site is chosen automatically; with several,
     `site` must be set in the configuration (the error message lists the options). Jira then runs through
     `https://api.atlassian.com/ex/jira/<cloudId>`; the chosen site (id and name, not secret) is stored in the database.
   - *GitHub:* the user token expires (GitHub App); the backend refreshes it before expiry with the refresh token. Atlassian
     rotates the refresh token on every refresh; the backend stores that too.
5. *Disconnect.* "Disconnect" in the app or `POST /api/oauth/{service}/revoke` deletes the tokens in `config/.env`. For
   GitHub the backend also revokes the token at the service (`DELETE /applications/{client_id}/token`). Atlassian offers no
   call for that; revoke access at id.atlassian.com/manage-profile/apps (the app points there). The tokens are always
   deleted, even if the service does not answer. The client secret stays; "Remove client ID" (with a confirmation) or the
   option "Also forget client ID and secret" at "Disconnect" removes the client ID from `config.toml` and the client secret
   from `config/.env`.
6. *When it stops working.* An expired or revoked access shows "not signed in" at the source. If the service rejects the
   refresh, the backend deletes the tokens: the service counts as disconnected and you sign in again. Network errors or
   service outages keep the tokens.

### GitHub App and organization

A user token of a GitHub App only sees repos on accounts where the app is **installed**. If your repos belong to an
organization but the app is only installed on your personal account, the sign-in works and the lists stay empty: GitHub
answers `404` (not visible) or `403` (permission missing) for each repo, and the sync keeps that as a small warning. Cockpit
therefore asks `GET /api/github/access` (read-only: `GET /repos/{owner}/{repo}` per configured *watched* repo – without any,
nothing is asked and no hint appears – plus `GET /user/installations` when something is hidden) and shows a hint instead of
"No pull requests yet" on the Reviews page, in the inbox, in the GitHub step and in the last step of the assistant. The hint
lists the affected repos and these steps:

1. Install the app on the organization that owns the repos (the page of your app on GitHub › *Install*; Cockpit links to it
   when GitHub tells the app's name).
2. If the organization is not offered, open the app's settings on GitHub. Under **Where can this GitHub App be installed?**
   choose **Any account**.
3. An owner of the organization may have to approve the installation.
4. The app needs the repository permissions **Contents** and **Pull requests** (at least read).
5. After you change permissions, accept them on the installation page; until then GitHub keeps the old ones.

**Cannot install the app on the organization?** Use a token instead: in the GitHub step choose "API token", save a
fine-grained personal access token (resource owner: the organization) and Cockpit uses it for the sync and the repo list
(`GET /user/repos` lists organization repos). Saving the token stores `auth = "token"` in `[github]`; an existing app
sign-in stays stored but is not used, and the step says so (disconnect it there if you do not need it).

Then press "Check again". Per repo the report says `visible`, `not_visible` (404), `no_permission` (403/401) or
`unreachable` (network, quota: nothing is known, so it is no "empty" either). "No pull requests" is only shown when every
configured repo is `visible`.

## Live updates and webhooks

By default the backend polls Jira and GitHub every `interval_s` (120 s) and pushes changes to the browser through the event
stream (`GET /api/events`; the browser reconnects by itself and shows "last synced …"). That needs no setup and stays the
default. **Webhooks are an optional accelerator**: when something changes, GitHub or Jira calls your Cockpit and it syncs
that source right away.

A webhook is **only a trigger**. Cockpit never takes data from the request: after a valid one it syncs the affected source
through the normal, authenticated API (merged: at most one sync per source every 5 seconds). Webhooks need a tunnel because
GitHub and Jira cannot reach `127.0.0.1`, and a native start (the routes accept only a loopback peer). **Cockpit installs
and starts nothing**; you run the tunnel and create the webhooks yourself, Cockpit never creates or changes a webhook at a
service.

1. **Switch on.** In the assistant, step "Live" ("Enable webhooks"), or in `config.toml`: `[server] webhooks = true`. Without
   it both routes answer `404`.
2. **Secret.** The assistant generates a random secret per source (`GITHUB_WEBHOOK_SECRET`, `JIRA_WEBHOOK_SECRET` in
   `config/.env`) and shows it **once**, so you can paste it into GitHub or Jira. It is never shown again; "Create new secret"
   replaces it. You can also set the variables by hand. Without a secret nothing is accepted.
3. **Tunnel** (manual, pick one; the port is the one of `COCKPIT_PORT`, 8787 by default):

   ```bash
   cloudflared tunnel --url http://127.0.0.1:8787     # quick tunnel, new https://….trycloudflare.com address at every start
   ```

   ```bash
   ngrok http 127.0.0.1:8787                          # needs an ngrok account; free plans may change the address
   ```

   Enter the https address under "Public address of the tunnel" (`[server] public_url`). It is only used to show you the two
   target addresses; Cockpit never calls it.
4. **GitHub.** Repo or App › Webhooks › Add webhook. Payload URL `https://<tunnel>/api/webhooks/github`, content type
   `application/json`, the secret, events: Pull requests, Pull request reviews, Pull request review comments, Check runs,
   Check suites, Issue comments. GitHub sends a `ping` right away (answered with `200`).
5. **Jira.** Administration › System › WebHooks › Create. URL `https://<tunnel>/api/webhooks/jira`, events: issue
   created/updated/deleted and comment created/updated/deleted. Jira Cloud admin webhooks with a secret sign the body
   (`X-Hub-Signature: sha256=…`); put the secret in that field. If your Jira cannot sign (automation rules), append the
   secret to the URL: `…/api/webhooks/jira?token=<secret>`. That is **weaker**: the secret travels in the address, may appear
   in logs of the tunnel or Jira, and does not protect the body. Prefer the signature.
6. **Check.** "Test locally" in the assistant sends a signed request from Cockpit to itself over loopback and proves secret
   and route without any external service. "Last received" per source (time and event type only, kept in memory) shows
   whether a real delivery arrived; at GitHub use Recent Deliveries › Redeliver.

Routes, status codes and signature checks: [architecture.md](architecture.md#webhooks) and
[security.md](security.md#webhooks-optional-internet-facing).

**Safety net for the poll interval.** While webhooks of a source arrive regularly (a relevant event within the last two
intervals) that source is polled only every `[sync] webhook_fallback_interval_s` (default 5 × `interval_s`, at most 10
minutes). When they stop, it returns to `interval_s` by itself. A manual "Sync now" always asks everything.

**Tunnel safety.** Through the tunnel only `/api/webhooks/github` and `/api/webhooks/jira` are meant to be reachable.
Everything else in Cockpit still insists on a loopback peer and a loopback `Host`, so it answers `403` to a foreign name, but
do not rely on one layer: configure the tunnel to forward only the path prefix `/api/webhooks/` where it can (cloudflared
ingress rules with `path`, ngrok traffic policy, or a reverse proxy in front), keep the secrets long and secret, and stop the
tunnel when you do not need it. The threat model is in [security.md](security.md#webhooks-optional-internet-facing).
