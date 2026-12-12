# Using the Cockpit app

A guide to the pages of the app. Setting up the services is in the [setup guide](setup-guide.md); the technical background
is in [architecture.md](architecture.md). The UI follows the browser language (German for `de*`, otherwise English); this
page names the English labels, with the German name in parentheses where it helps to find a button.

**Navigation.** A floating glass pill at the bottom edge on every screen size: Tasks (Aufgaben), Reviews, Agents (Agenten),
Overview (Übersicht) and **More** (Mehr). "Tasks" is the whole inbox; its filters (All, Me, Team, Snoozed) are switched on
the page, and it opens with the filter chosen last (saved per browser; "Me" at first). "More" opens a menu with the other
pages (Log, Limits & rules, Notifications, Setup), the connection states of Jira, GitHub and the agent, and the language
switch. The lists of pull requests and agent runs are the first column of their pages, and every column scrolls on its
own. Details: [Layout and navigation](architecture.md#layout-and-navigation).

**Language.** The app starts in the language of the browser; change it in the "More" menu ("Language") or in the first step
of the setup assistant. The change applies at once and is saved in the workspace. The agent writes its plans and summaries
in the same language. Review comments and the text of pull requests follow the language of the pull request or ticket
instead (see the end of this page); the `pr_language` of a repo is the team default. Texts from Jira and GitHub stay as
they are.

## Pages

| Page | Address | What it does |
|------|---------|--------------|
| Setup | `#/setup`, `#/setup/<step>` | state and next step per service: sign in to / disconnect Jira and GitHub, check the agent endpoint, detect the container runtime |
| Tasks | `#/tasks` (the filter chosen last), `#/`, `#/mine`, `#/team`, `#/snoozed` | inbox of tickets and pull requests, filtered by switchable rules (mention, review request, blocked PR, overdue ticket, agent done, assigned); snooze; change status, create a branch, reply, assign the agent; edit a ticket; pull requests link to their ticket automatically (the ticket key in the branch name, title or description; there is no manual linking), the section "Development" lists every linked pull request with branch, state and checks; search; the "Filter" button with the number of active filters; keys `↑↓`/`j k`, `e`, `r`, `s`, `u`, `/` |
| Pull requests | `#/review/acme/app/87` | the list on the left has a "Filter" button (see [Reviews filter](#reviews-filter)); the description and all comments are shown as Markdown (no raw HTML); tabs "Files" (file tree with +/− counts, one collapsible diff per file, "Viewed" per file, long diffs cut at 300 lines with "Show more") and "Commits" (a click shows only that commit's diff, read only); select lines and write your own comments; approve, reject or edit comments of the agent; send the review; checks with log; merge (only you); "Create ticket" for a pull request without a ticket (see "New ticket" under [Inbox filters](#inbox-filters)); before "Review PR" a switch Automatic / German / English picks the language of the agent's comments |
| Overview | `#/overview` | open entries and load per person; "Stuck" shows failed checks, waiting reviews, tickets without a branch, agents waiting for you, and agent branches ready for a pull request |
| Notifications | `#/notifications` | per occasion switch the browser notification on or off; quiet hours; permission request by button (Cockpit never asks by itself); test notification |
| Agent | `#/agent/APP-142` | assignment with options; plan for approval; answer questions, send hints, pause; history as a conversation; for a finished run "Create pull request" (preview, editable); finished runs whose pull request is merged or closed (see below); "Clean up" |
| Limits & rules | `#/limits` | prices per million tokens, budget per run and month, time limit, parallel runs; per repo allowed/forbidden paths, required tests, instructions and plan requirement; usage today and this month |
| Log | `#/log` | every change with time and author (you, the agent, System) |

## Inbox filters

The "Filter" button at the top of the inbox shows the number of active filters as a badge and opens the **filter dialog** (a
centered card on wide screens, a sheet from the bottom on narrow ones). The dialog holds the Jira project, every filter
below, and the attention rules ("Mention", "Review request", … and "Status follows the pull request"; these switches act at
once). Filters combine with AND. "Apply" applies the edits together, "Reset" puts the edits back to the start state. The
applied filters are saved with the workspace, so they survive a reload. Every active filter is also a chip under the button;
its "✕" removes only that filter.

| ID | Label | Choices (default first) |
|----|-------|-------------------------|
| `source` | Source | All · Jira · GitHub (covers pull requests and GitHub Projects tickets) · GitHub Projects · OpenProject (each shown for the provider in use) |
| `sprint` | Sprint (tickets only) | Current sprint · All open · Recently updated (14 days) · Backlog (no sprint) · Planning (by sprint) |
| `project` | Ticket project | all · each Jira project or OpenProject project identifier (a pull request counts to the project of the ticket key in its branch name or title) · No ticket (pull requests without a key) |
| `repo` | Repo | all · each repo (pull requests only) |
| `person` | Assignee | Everyone · Me · Unassigned · each person of the tickets (a Jira ticket without assignee has no owner) |
| `reporter`, `watched`, `type`, `priority`, `status`, `label` | Reporter, Watched by me, Type, Priority, Status, Label | all … |
| `done` | Done entries (tickets only) | hide · show |

"Current sprint" behaves like "All open" as long as no ticket carries sprint data (a project without sprints; the source
state then says so). Pull requests of colleagues never raise attention or notifications: only pull requests with a relation
to you (author, requested reviewer, assignee) can. In the inbox they are listed in the tabs "All" and "Team"; the tab "Me"
holds only your own entries. On the Pull requests page (`#/review`) the "Whose" selection (default "All") lists the pull
requests that concern you in every repo plus all open pull requests of the watched repos (`[github] repos`); "Mine" keeps
only those that concern you. To watch a repo, see [Reviews filter](#reviews-filter).

The Jira project and sprint choice also decides what the sync fetches (queries: [configuration.md](configuration.md#jira)).

**Assignee of a ticket.** In the ticket detail the assignee is a search field with suggestions: people already seen in the
workspace come first, then Jira's own search for people the ticket can be assigned to (`GET /api/tickets/assignable`, read
only). For a Jira ticket, choosing one assigns the ticket in Jira first and only then in Cockpit; a refusal by Jira
changes nothing. Cockpit keeps no Jira account IDs: it looks the person up by display name among the people Jira lets
tickets of the project be assigned to, and refuses when no one or several people carry exactly that name (then assign
the ticket in Jira itself). Priority, title and description of a Jira ticket go to Jira the same way; only the fields
you changed are sent, so an untouched description keeps its formatting in Jira. An edited description, the description
of a new ticket and a comment are read as Markdown: headings, bullet and numbered lists, code blocks, inline code, bold,
italic and links (`http`, `https`, `mailto`) arrive formatted, a line break stays a line break, and everything else
arrives as written.

**Sprint of a ticket.** The ticket detail of a Jira ticket has a "Sprint" row: the active and planned sprints of the
project's boards, with the names and in the order Jira's backlog shows them, and "Backlog" (no sprint). Choosing one
moves the ticket in Jira first (`PUT /rest/api/3/issue/{key}` with the site's sprint field; an empty field is the
backlog) and only then in Cockpit; a refusal by Jira changes nothing. The list comes from Jira's Agile API
(`GET /api/tickets/iterations`, read only). The Atlassian sign-in (OAuth) does not include the rights of Jira Software, so with
it the list holds only the sprints the synced tickets stand in, and empty planned sprints are missing; the row says so.
With an API token the list is complete. Moving works with either sign-in.

**Planning.** The sprint view "Planning (by sprint)" groups the open Jira tickets of one project like Jira's backlog:
the active sprint, the planned sprints in Jira's order (empty ones included), then the backlog, each with its number of
tickets. Pull requests are not shown. The project is the chosen Jira project, else the ticket project of the filter, else
the only project the tickets belong to; without one the list asks for it. Every ticket and every section head has a
checkbox. With tickets chosen, a bar above the list moves all of them at once ("Move to …"): one move per ticket as in
the ticket detail, tickets already there are skipped. The sync then fetches all open tickets of the project. With a
ticket provider that plans in sprints or versions (Jira, OpenProject) connected, every section head also has "New ticket", which opens the dialog
"New ticket" (below) with the planning project and the sprint of that section chosen ("Backlog" for the backlog); you can
change both before you create it.

**New ticket.** "New ticket" next to the filters (shown when the chosen ticket provider is connected) opens one dialog for
every provider. Which fields it shows is what the provider takes for a new ticket (`Capabilities`, see
[architecture.md](architecture.md)); title and description are always there. Nothing is sent before the click on "Create
ticket", and the lists come from the provider (read only) when the dialog opens.

- **Jira:** project, issue type (sub-tasks are not offered, because they need a parent), and three optional fields: sprint
  (the active and planned sprints, or "Backlog"), assignee (the same search as in the ticket detail) and priority. Changing
  the project resets the three optional fields. Jira creates the ticket first, and it then shows up in the inbox with Jira's
  key, in the backlog.
- **GitHub Projects:** project, the repo to create the issue in (`owner/name`, first the repo of a ticket already in the
  inbox), the column it starts in (optional; the default is what the project sets), the optional assignee (the people the
  repo lets you assign) and priority (the project field `Priority`), and the description as Markdown. GitHub creates the
  issue, which is added to the project; a column that is chosen is set afterwards.
- **OpenProject:** project, type (the work package types of the project), the version (open versions, or "Backlog" for none),
  assignee (people and groups of the project; the same search as in the ticket detail) and priority, and the description as
  Markdown. If the project requires further custom fields for the type, they appear below the description (text, long text,
  numbers and single choices; any other kind is named and blocks creating, see below). OpenProject creates the work package
  first, and it then shows up in the inbox with its key `OP-<id>`; version, assignee and priority are set afterwards, one by
  one.

If the provider refuses, the message names its reason and nothing is booked. After the ticket is created, the chosen sprint,
assignee and priority are set one by one, as in the ticket detail; a field left at "Default" (or "Backlog") is not sent. If
one of them fails, the ticket stays created, the others are still set, and the message names what is missing.
The agent can write title and description for you, see [Ticket drafts](#ticket-drafts).

If the project requires more for the chosen issue type (Jira, for example "Epic Name"), the dialog shows those fields below
the description, and "Create ticket" is enabled once they are filled in. It can fill in text, numbers (with a point for
decimals) and single choices. If a required field is of another kind (for example a person or a list of components), the
dialog names it, "Create ticket" stays disabled and this kind of ticket has to be created in the ticket system itself.
Fields with a default value are not asked. If the required fields cannot be read, the dialog says so; a missing one is
named when you create the ticket.

**From a pull request.** On the Pull requests page, a pull request that belongs to no ticket and names none in its branch
or title shows "Create ticket" (with the ticket provider connected). It opens the same dialog with the title and description of the
pull request; the project is the one planning would show (Jira), else the first in the list. After the provider confirms
creation, Cockpit links the new ticket to that pull request locally and replaces the button with "Open ticket". It does
not edit the pull request on GitHub. Cockpit checks again before creating the ticket, in case the pull request acquired
a ticket while the dialog was open.

## People per source and "My team"

Jira people and GitHub users are different identities, and the same person often has both a Jira display name and a GitHub
login. The Overview therefore never mixes them by guess:

- **Source filter:** under the title a segmented control "All / Jira / GitHub", saved in the workspace like the other
  filters. People, load and "Stuck" follow it.
- **Sections:** under "All" the list has the sections "Jira and GitHub" (you, the agent and linked people), "Jira" and
  "GitHub". A person appears once per source; the same name in both sources stays two people.
- **Linking (optional):** choose a person and use "Is the same person as …" in the detail: search the name in the other
  source and pick it. The two then show as one person with both sources under "All"; "Remove link" splits them again. Every
  name has at most one link. Nothing is written to Jira or GitHub.
- **You** need no link: your Jira account and your GitHub login are both known, so "You" is one person with both sources.

On the Overview the button "My team" opens a dialog with the Jira teams seen in the synced tickets (the "Team" field, see
[configuration.md](configuration.md#jira)). Choose one or more teams and "Apply"; "Include tickets without a team" (off by
default) also shows tickets without a team. With no team chosen everything shows, and a hint says you can choose your team.
With a choice, the Overview (people, load, "Stuck", lists) and the inbox filters "All" and "Team" show only tickets of those
teams; people appear only if they have such entries, "You" and "Agent" always stay. What is yours (filter "Me", entries
assigned to you) is never hidden. A pull request is not filtered unless it is linked to a ticket (its branch, title or
description names the ticket key, or the ticket carries it) and none of its tickets is shown. Display only: nothing is
written to Jira.

## Tickets from GitHub Projects

With `[github_projects]` set up (see [setup-guide.md](setup-guide.md#github-projects-tickets-without-jira)) the project
items appear as tickets with the badge "GitHub Projects":

- **Key.** `acme/app#123`; a draft issue (it lives only in the project and has no number) is `acme/3#draft-1a2b3c`. In texts
  of that repo the short form `#123` is understood, and pull requests are linked to the ticket by `#123`, `owner/repo#123`
  or `Fixes #123` in branch, title or body, or by GitHub's own connection (the "Development" section lists them with their
  checks).
- **Status.** The columns of the project's status field map onto Open / In progress / Review / Done by their names ("In
  Progress", "In Review", "Done" …; a column Cockpit cannot place takes its position in the row). A closed issue without a
  status column is "Done".
- **Lists and filters.** "All / Me / Team": a ticket is yours if you are one of its assignees. The source filter has an entry
  "GitHub Projects". The sprint view "Current sprint" uses the iteration field; a ticket without an iteration stays visible.
  "My team" uses the project field `Team`. Repo and label filters work on the issue's repo and labels.
- **Detail.** Body and comments are shown as Markdown; the detail lists assignees, milestone, project, issue type, parent,
  sub-issues and every other project field (number, date, text, iteration, single select).
- **Agent.** The repo of the issue is offered first when you start the agent; the pull request it opens carries `Fixes #123`.

**Changing things.** Only on your click, and GitHub is asked first (if it says no, nothing changes in Cockpit and the
message names the missing right): the status buttons move the item to the matching column of the project; "Assigned to"
assigns or unassigns (the search lists the people the repo lets you assign); labels are added and removed in the section of
the project; "Close issue" / "Reopen issue"; "Edit" changes title and text (also of a draft); the comment box posts a
comment; priority and every other project field have their own control (empty clears the field); a draft shows "Convert to
issue" with the repo to create it in; and "New ticket" next to the filters (see "New ticket" above) creates an issue in a project
(optionally in a column) and adds it to the project. If GitHub creates the issue but cannot confirm adding it to the project,
Cockpit names the existing issue so you can add it without creating another. If only the starting column fails, the issue
is still booked and Cockpit shows a warning. "Status follows the pull request" brings the status of a linked ticket in line on your
screen when the pull request moves; it does not write to GitHub by itself.

## Tickets from OpenProject

With `[openproject]` set up (see [setup-guide.md](setup-guide.md#openproject-tickets-without-jira)) the open work
packages appear as tickets with the badge "OpenProject". Cockpit writes to OpenProject only on your click and only as far as
the account of the API key may (rights per action: [setup-guide.md](setup-guide.md#openproject-tickets-without-jira)); the
controls follow the provider's capabilities, like for Jira:

- **Status.** The buttons move the work package to the status of its workflow that means Open, In progress, Review or Done
  (the same rule as for reading). If the workflow offers no such status from where the work package is, nothing is sent and the
  message says so.
- **Assignee, priority, title, description, comment.** As for Jira; the description and the comments are Markdown, as
  OpenProject stores them. Assigning takes a person or group of the project by exact name.
- **Version.** The sprint row of the detail and the planning view move a work package into an open version or out of every
  version ("Backlog").
- **Conflicts.** If somebody changed the work package at the same moment, Cockpit reads it again and sends your change once
  more; if OpenProject still refuses, its reason is shown and nothing changes on your screen.
- **Not offered:** labels, closing apart from the status, attachments.

- **Key.** `OP-<id>` (`OP-123` is the work package number); the number links to `<url>/work_packages/<id>`. A pull request that
  names `OP-123` in its branch, title or description is linked to it like a Jira ticket.
- **Status.** A status that OpenProject marks as closed is "Done"; for the others the name decides: "review", "test" or
  "developed" is Review, "progress", "develop", "doing", "started" or "implement" is In progress, everything else Open. The
  priority is taken from the name in the same way ("Immediate", "Urgent", "High", "Normal", "Low").
- **Description and comments.** The description is shown as Markdown; the comments come from the activity list of the work package.
- **Versions.** A version of the project is the work package's sprint. An open version that has begun (or has no start date)
  counts as active, one that starts later as planned, a closed one as closed. "Current sprint" shows the active versions;
  "Planning (by sprint)" groups the open work packages of one project by version, then the ones without a version, with the
  number per section, and moves them like sprints.
- **What is loaded.** Open work packages only, the newest 200 by update time; when there are more, the sync card says so. Set
  `[openproject] projects` to narrow it down.
- **Lists.** "All / Me / Team": a work package is yours if you are its assignee; the others count to "Team".

## Ticket drafts

When the agent is set up, the dialog "New ticket" has a section **Write with the agent**, the same for every provider.
Describe the problem and click "Write a draft". The agent reads the code (the default agent repo where the provider has
issue types, as Jira and OpenProject have; the repo of the issue where it asks for a repo, as GitHub Projects does) and proposes a title, a description in Markdown with acceptance criteria where useful, an issue type
(Jira, OpenProject) and a priority. An empty dialog is filled right away; if you have already typed a title or description, the draft
waits until you click "Use draft". Check and edit the text. The priority is a suggestion shown next to the draft; it is
not set on the ticket by itself.

**Only your click on "Create ticket" reaches Jira, OpenProject or GitHub.** The agent works on a read-only copy of
the repo, creates nothing and pushes nothing. There is one draft per dialog at a time; you can close the dialog while it
is written and open it again later. "Cancel draft" stops it. A draft costs tokens like any agent run: it counts for the
budgets, the time limit and the number of parallel runs in "Limits & rules". A draft that reaches a limit ends without a
proposal.

## Reviews filter

The Pull requests page lists the open pull requests that concern you (author, review requested, involved) in **every repo
your GitHub access can see**, plus all open pull requests of the repos you watch (see "Watching repos" below and
[configuration.md](configuration.md#several-repos)). Nothing in the setup limits this by Jira project or repo. The "Filter"
button above the list opens a dialog:

- **Whose:** "All" (the default: everything the list loads) or "Mine" (only what concerns you).
- **Repos:** every repo that has pull requests, grouped by owner or organization, each with its number of pull requests;
  tick an owner to choose all its repos. A search field appears when there are more than eight repos. Nothing ticked means
  all repos.
- **Ticket projects:** choose projects of the active ticket provider (Jira, GitHub Projects or OpenProject) to keep PRs
  linked to those tickets. Combine this with repos to further narrow the list.
- **Current board:** follows the selected project in Tasks instead of the saved manual repo and project selections.
  With no single project selected, it shows PRs linked to tickets from the active provider. Switching back restores
  the manual filter. These choices do not change what is synced. A PR opened directly by its URL can remain open in
  the detail pane without appearing in the filtered list.

**Watching repos.** "Watch repos" next to "Filter" is separate from the display filter. It offers repos from your list
that are not already watched, then every repo your access can see (`GET /api/github/repos`, read only) and a field to add one by hand. "Save" writes `[github] repos`
(`PUT /api/config`), and the next sync loads all open pull requests of the chosen repos.

**Sections.** The list is grouped by repo: one section per `owner/name` with a header that shows the number of pull requests
(and, in a badge, how many need your attention: a review requested from you, or your own pull request with requested
changes). Sections with the most pull requests that need you come first, then alphabetically. With only one repo the list has
no header. With many repos (eight or more, from more than one owner) the repos sit under a header per owner or
organization. A click on a header collapses or expands it; the collapsed ones are remembered per browser (`localStorage`).
With the focus in the list, ↑ and ↓ move to the previous or next pull request and skip collapsed sections. A link to a pull
request (`#/review/acme/app/87`, "Go to entry") opens it, expands its section if needed and scrolls the entry into view.

"Apply" stores the choice with the workspace, so it is still there after a restart; "Reset" clears it. The filter only
narrows the list, not the sync. A line under the button shows the current board or the number of selected repos
and projects, together with "Show all".

## Agent runs

**Choosing the repo at the start.** The start dialog of a ticket has a searchable list of every repo your GitHub access can
see. The suggestions come first, each with a short reason: the repo of the issue, used before for tickets of the same Jira
project, has a pull request or branch for this ticket, named in the ticket, or the default repo. Without a choice the agent
starts in the default repo (`[agent] repo`, or the only configured repo); with several repos and no default the start asks
you to choose. A valid `owner/name` that is not listed can be used as typed. The first time the agent works in a repo,
Cockpit reads its default branch (and a branch pattern proposal from `CONTRIBUTING.md`) from GitHub and remembers it in
`[[agent.repos]]`.

### Working in several repos at once

You can tick **more than one repo**. The first one is the main repo. The agent works in all of them at the same time and
changes only those the ticket needs. Each repo gets its own branch (named by the rules of that repo) and its own pull
request. On the run page the section "Repos of this run" shows every repo with its branch and its state: *Unchanged*
(nothing was pushed), *Pushed*, *Pull request created* or *Push refused* (with the reason). If one repo is refused – for
example because of a forbidden path – the other repos are still pushed. You create the pull request per repo with its own
button; the text of each lists the other pull requests of the same run. Deleting the branch after the merge also works per
repo. The pull requests show up in the ticket under "Development" as usual, because they all carry the ticket key.

More about agent behaviour (questions, steering, follow-up jobs, costs, limits, rules per repo) is in
[architecture.md](architecture.md#agent-behaviour).

### What a run leaves behind

Containers are started with `--rm`, and the clone under `<data>/agent/runs/<run>` is deleted when a run ends (it only stays
while a run is halted by a limit or waits for you). What can remain is the branch on GitHub, the run in the list and, after a
pause or a cancel, a clone.

- **"Done".** The sync asks GitHub about the pull request of every quiet run (finished, ready, paused or halted – never one
  that works). If it is merged the run gets the state **"Done (merged)"**, if it is closed without merging **"Done
  (closed)"**. A paused or halted run is ended first, and its clone is deleted. Starting the ticket again clears the state.
- **Hidden by default.** The list of runs hides done runs. The switch **"Show finished (n)"** above the list (only shown
  when there are any) brings them back; the run you have open stays visible.
- **"Delete branch".** On a done run that Cockpit implemented, the pane shows the branch and the button. Pressing it opens a
  question that names the branch; only on confirmation the backend deletes exactly that branch on GitHub. The button is off,
  with the reason next to it, unless **all** hold: the pull request is merged or closed, the branch fits the branch pattern
  of the repo, it is not the base branch, the default branch of the repo or a protected branch, it is the head of that pull
  request and the branch the run pushed. The backend reads this from GitHub again at the click. Nothing deletes a branch by
  itself.
- **"Clean up".** The button under the list of runs first shows a preview: containers with the label `cockpit.run` that
  belong to no working run, and folders under `<data>/agent/runs` that no active run uses. Only after "Remove now" they are
  removed (containers with `docker`/`podman rm -f`, never via the socket). The image and containers without the label are
  never touched. If the container program is not reachable, only folders are listed. The removal re-checks every item and
  skips whatever started working in the meantime.
- **Removing finished runs: "Remove" and "Remove all finished (n)".** Every run in a final state – done, cancelled or failed,
  halted by a limit, or "done" – has the button **"Remove"** under its buttons, and the list has **"Remove all finished
  (n)"** with the number of runs that go. Both ask first and say that the change is local. Runs that work, wait for approval
  or an answer, or are paused cannot be removed: cancel them first. Only the run disappears from the list of this computer;
  branches and pull requests on GitHub are never touched. Containers with the label `cockpit.run` that carry the name of a
  removed run, and its folder under `<data>/agent/runs`, are removed right after (the same code as "Clean up"). The removal
  is saved with the workspace, so the run does not come back after a sync, a reload or a restart of the server. The
  consumption is a separate ledger: the spend of the month and the day keeps the cost of removed runs, so the budget limits
  stay correct.

### Language of agent reviews and pull request texts

Agent reviews (summary, comments, suggestions) are written in the language of the pull request, German or English. The
language is chosen in this order:

1. the switch in the review panel (Automatic / German / English), if you set it to German or English;
2. the language detected from the title and description of the pull request, plus the description of the linked ticket if
   the pull request description is short. Detection counts typical German and English words and umlauts; it stays silent for
   very short, code-only or mixed texts;
3. the `pr_language` of the repo in `[[agent.repos]]` (the team default);
4. English.

The review panel shows the result, for example "Review language: English – detected from the PR description". The same rule
(without the switch) writes the pull request texts and commit messages of the agent's own runs: detected from the ticket,
else the repo's `pr_language`, else English. Nothing is sent without your approval.
