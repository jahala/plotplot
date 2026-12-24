# Adapter manifest: what one adapter reads, how it runs, and on what terms

The contract every mull adapter's manifest follows. mull owns its content. It sits beside the record contracts: a record says what one person said, what a page showed or what a number was, and the manifest says where it was read, how, and under what terms. mull reads the manifest before it runs the adapter (`contracts/protocol.md`), and readers use it to decide which records may count: glean scores a need only on sources that reach its people, and reports an audience no source reaches as a gap.

Schema: `contracts/adapter.schema.json`. Fixtures: `contracts/fixtures/adapter/`, a stream adapter (`valid.json`), a generic forum adapter (`valid-forum.json`), a probe with a categorical metric (`valid-categories.json`), the same probe reading pages under one posture (`valid-reads-pages.json`), a discover adapter that names the adapter it feeds (`valid-feeds.json`), the same adapter naming the forum software it reads (`valid-engine.json`), and the stream adapter stating the source's posting rules (`valid-posting.json`), its volume (`valid-volume.json`) and where the source states its counts (`valid-counts.json`), and a forum adapter naming the setting that decides its channel (`valid-channel-from.json`). Tests: `contracts/test/adapter.test.sh` here, and `test/contracts.test.ts` in mull, which pins these fixtures.

## The shape

One JSON object per adapter, kept beside the adapter's program.

| Field | Required | Meaning |
|---|---|---|
| `adapter` | yes | the adapter's id; every record it writes carries it as `source` |
| `version` | yes | the adapter's version; a change to how it reads a response is a new major version |
| `protocol` | yes | the protocol version it speaks, `"1"` |
| `run` | yes | the program and its arguments, run from the adapter's folder, never through a shell |
| `source` | yes | the source's own name and home address |
| `kind` | yes | `discover`, `expand` or `stream` |
| `emits` | yes | the record kinds it writes: `post`, `document`, `observation`, `subject`, `reaction`, `change`; empty for discover |
| `reaches` | yes | `hosts` it may fetch from, whether it reads `files`, for a generic adapter `config_hosts`, the configuration property naming more hosts, and for an adapter that reads files `config_paths`, the configuration property naming the files or folders it may read |
| `config` | yes, may be null | for a generic adapter, the JSON Schema its capture plan configuration must satisfy; a setting's `default` states what the adapter's program does when the setting is left out (below) |
| `channel` | for expand and stream | how it fills a record's `channel`, in a sentence |
| `channel_from` | no | for expand and stream, the configuration properties that decide the channel, such as `["subreddit"]` (below) |
| `feeds` | discover only, no | the expanding adapter that reads its found addresses, the configuration property they go into, and its own settings that carry over (below, Kinds) |
| `engine` | no | for an adapter that reads a whole site of one forum software, that software, named as the forum-engine probe names it (`discourse`, `phpbb`), so a caller picks a site's reader by the engine the probe reported |
| `targets` | no | the adapter whose posts this adapter's reactions and changes point at, when they are another adapter's, such as `github-issues` for an adapter that reads issue timelines; mull resolves each `target_address` among that adapter's posts. Left out, they point at the adapter's own posts. Only an adapter that emits `reaction` or `change` names it |
| `identity_space` | for expand and stream | where an author's handle names one person: the platform's account space as its host name, such as `github.com` for every GitHub repository, or `channel` when each channel has its own people; mull hashes authors over it |
| `audiences` | yes | the groups of people the source reaches, in words a compass would use |
| `carries` | yes | the kinds of signal the source carries (below) |
| `volume` | no | the source's recent volume, last measured (below) |
| `counts` | no | where the source states its own counts of openings and replies (below) |
| `terms` | yes | the source's terms as read, and the adapter's verdict (below) |
| `terms_per_site` | no | true when each configured site has its own terms, which its capture plan entry then carries |
| `reads_pages` | yes | true when the adapter reads a site's own pages, as a visitor's browser would, false when it reads an interface made for programs. Every manifest states it, so a page reader cannot go without robots.txt by leaving it out. A fact about the adapter, not a policy: mull asks the site's robots.txt before the adapter's first fetch there whenever `reads_pages` or `terms_per_site` holds |
| `access` | yes | what reading the source needs (below) |
| `private` | yes | whether the source is a private stream the owner consented to |
| `split` | for expand and stream | for each kind it emits, where each field is read from (below) |
| `categories` | for a categorical metric | for each categorical metric its observations carry, every name it may write and the fixed rule that gives each (below) |

### Kinds

- **discover** finds places and returns addresses. It writes no record, so it has no `split`, no `channel` and an empty `emits`. Search is discovery and never evidence. A discover adapter whose addresses one expanding adapter reads names it under `feeds`: the fed `adapter`, the `address_field` of that adapter's configuration the found addresses go into, and the settings of its own configuration that `carries` over unchanged, such as the site. A caller then turns found addresses into the fed adapter's configuration, checked against that adapter's schema, without knowing either adapter.
- **expand** reads one address into records, one post per person's post.
- **stream** reads a channel over a window, with a cursor.

One adapter has one kind. A source read two ways gets two adapters.

### Settings and the channel

A tool that proposes reads needs to see when two proposals name one place. `channel` says it in words a person reads; `channel_from` (optional) says it for a program.

- Two plan entries for one adapter that are equal in every property `channel_from` names read the same channel, whatever their other settings say. `{"subreddit": "WFH"}` and `{"subreddit": "WFH", "limit": 50}` are one place under `["subreddit"]`.
- One channel is not one read. A limit, a query or a forum within a board changes which posts a run keeps, so a caller that joins two entries still chooses which settings to run.
- The list is empty when the adapter has one channel for every configuration, such as a site read as one community.
- Left out, the settings do not decide the channel. The source's answers do, as when a search's hits each sit in a repository of their own.

Every name in the list is a property of `config`. JSON Schema cannot compare the two, so mull's own tests hold it.

A setting's `default` in the `config` schema is what the program does when the setting is left out, so an entry that gives a setting at its default is the same read as one that leaves it out. mull does not fill it in. A setting whose value depends on another when left out has no `default`, and its description says what happens.

### What a source carries

`carries` takes the signal kinds of the umbrella's plan for reading the world (`jahala/plotplot:docs/plans/reading-the-world.md`): `wanting`, `paying`, `building`, `harm`, `stranded`, `movement` and `own`. A new kind is a change to this contract. An adapter that reads no one's words, such as one that reports which software a site runs, carries none, and its list is empty. The word is `carries` because a post's `signals` already means the numbers a source gives about one post.

### Volume

`volume` (optional) is the source's recent volume, last measured, as facts: one entry for each kind of post counted, since a source such as Hacker News has stories and comments at different rates. A place where people no longer post can still answer every search, so a caller looking for where people ask now needs to see that before relying on it. In each entry, `measured_on` is the day it was measured. `what` says in words what was counted, such as "questions asked on stackoverflow.com". `per_days` is the span counted over, and `count` is how many fell in it. `how` says where the number came from: an API's total for a date range, or a page. Left out, the volume has not been measured. A generic adapter's places carry theirs in each capture plan entry, in the same shape (`contracts/capture-plan.md`). A run's own count of the posts it stored, by age, is the reader's to report, beside its records.

### Counts

`counts` (optional) says where the source states its own count of what people said, so a caller can set what was kept beside what the source says there was, from kept answers alone. An opening is a post that starts a thread: a story, an issue, a question. A reply is a post under one.

- `openings`: `pointer` is a JSON Pointer (RFC 6901) into each listing or search answer the adapter fetched, such as `/nbHits` or `/total_count`. The number there is the source's count for the whole listing or search the answer belongs to, so every page of one search states the same number.
- `replies`: `signal` names the key among an opening post's `signals` that holds the source's count of replies under it, such as `num_comments`. The adapter writes that number with the post, under the source's own field name (`contracts/raw-item.md`). It is a signal and not a pointer because one listing answer holds many openings, and only the adapter knows which entry is which post.
- `says` in each: what the number counts, in words.

The counts are facts about the source at the moment of the read. A reply said after the read, or a post the source deleted, makes kept and stated differ without any fault in the read; the caller that compares them sorts that out. Left out, the adapter reads no count the source states.

### Terms

What the source's terms say, as read, as fact. A manifest never decides whether a use is allowed: mull serves many owners, and each owner rules for their own use, in their capture plan (`contracts/capture-plan.md`).

- `url` and `read_on`: where the terms were read, and the day.
- `licence`: the licence of what people post, as the terms name it, or the terms' own words when they name none.
- `attribution`: whether a reader that quotes a record must attribute it, and how. `required` is `not-stated` when the terms say nothing, never a guess; a reader that quotes treats it as required and shows the item's address.
- `commercial_use`: `allowed`, `forbidden` or `not-stated`.
- `rate_limit`: requests per span of seconds, `stated_by` the `source` or, when it states none, the `adapter`, which then keeps its own. mull holds this limit as a budget per span, whatever any ruling says.
- `restrictions`: each clause that restricts reading the source by program or using what is read, quoted, with where it was read. Empty when the terms restrict nothing.
- `posting` (optional): what the source's own rules say about posting there, as fact, for a tool that may post on the owner's word. `promotion` is `allowed`, `limited`, `forbidden` or `not-stated`. `limited` means allowed only under a stated condition, such as a weekly thread, a share of one's posts, or a disclosure. `rules` quotes each clause on self-promotion, links, disclosure or automated posting, with where it was read. Left out, the rules have not been read. That differs from `not-stated`, which means they were read and say nothing. A manifest never decides whether a post is allowed. The owner's campaign does, under these facts.
- `deletion`: whether the source requires that what was read be deleted when its author deletes it or after a time, how soon, and how. mull complies, whatever any ruling says. `required` is `not-stated` when the terms say nothing, never a guess; mull treats it as required and deletes what the source reports deleted.

A generic adapter that reads many sites (`terms_per_site: true`) states the software's own limits here, and each capture plan entry carries the site's terms in the same shape. Each capture plan entry may carry the place's own `posting`, in the same shape, since a place within a source (a forum, a subreddit, a repository) keeps rules of its own.

### Access

`access` replaces the earlier `key`. It says what reading the source needs, so access that is not ready reaches the owner as a request instead of failing a run.

| Field | Meaning |
|---|---|
| `method` | `none`, `api-key`, `bearer`, `oauth2`, `basic`, `session-login`, `signed-request` or `export-file` |
| `credentials` | each secret by its Keychain name and whether it is `refreshed`; empty for `none`, at least one for a method that sends a credential. mull reads them at the moment of the call; the adapter never sees them |
| `account` | whose account the calls run as; null for `none` |
| `automation` | whether that account's terms allow a program to use it: `allowed`, `forbidden` or `not-stated` |
| `obtain` | `how` access is obtained, whether it needs `approval`, its `cost`, and its `status`: `ready`, `requested`, `not-started` or `refused` |
| `scopes` | the `least` scopes that do the job, and whether they are `read_only` |
| `expiry` | when access ends and how it renews; null when it does not expire |
| `human_step` | a step a program must not take alone: two-factor, a captcha, a login the terms forbid automating; null when there is none |
| `paid` | true when each call costs money |
| `cost` | when paid | what each call costs as the source states it, with `read_on` and `url`: a flat `per_request_usd`, or for a source priced by tokens or size an `estimate` saying how the cost is computed; well settles the real charge |

Calls that cost money or need a credential go through well (`jahala/well`), the garden's one door. mull sends each such request under `well run`, which reserves the estimate from `cost` against the capture plan entry's `budget` before sending, holds the owner's cap, reads the credential from the Keychain into the one sending process, settles the real charge, and never resends a call that may already have been charged. mull and the adapter never hold a secret.

One rule is held by the schema whatever any ruling says: a `human_step` makes the method `export-file`, so the owner exports the data and the adapter reads the file. mull never works around a captcha, two-factor or a login it was not given. An account whose terms forbid automation is a restriction like any other, ruled on in the capture plan. well, when it exists, owns each secret's life: storage, reading at call time, refresh, and a warning before expiry (`jahala/plotplot:docs/ideas/well.md`).

### Split

For each kind the adapter emits, `split` names each field the adapter writes and where it is read from in a response, in a sentence a person can check against a recorded response. An adapter whose source says what an account is writes `author_kind` (`person` or `bot`) and names where it reads it in `split`. Field names are those of the protocol's `record` lines (`contracts/protocol.md`): `handle` for the author, `parent_address` for the parent. A field the source does not give says so. The keys of `split` are exactly the kinds in `emits`.

### Categories

An adapter whose observations carry a name instead of a number (`contracts/observation.md`) lists, under `categories`, each such metric with every name it may write. Each name has a `rule`: what in the source's answer gives that name, in a sentence a person can check against a recorded response, such as a field the source sends about itself or a marker in its page. The rules are fixed and are tried in the order listed; the contract names no category itself. A name for "read, and no rule matched" may be listed with that as its rule. A source that could not be read is a skipped line, never a name. mull refuses an observation whose value is not listed for its metric.

## Rules a reader may rely on

- **One source per adapter.** An adapter's records all carry its `adapter` id as `source`.
- **The manifest is read before the source.** No adapter reads a host its manifest does not name, and no capture plan entry runs on a source with restrictions unless its owner's ruling allows it.
- **Same version, same records.** The same response under the same major version gives the same records.
- **Audiences are claims to check.** An audience names whom the source reaches by who posts there, not whom the reader hopes to hear.
