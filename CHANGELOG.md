# Changelog

All notable changes to crab-r are documented here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning is
[SemVer](https://semver.org/spec/v2.0.0.html).

## 0.5.6

Fixes from a review of 0.5.5, three of them reproduced as crashes or wrong
answers before they were fixed, with the performance work that went with
them and the sibling releases. No public item is removed; one behaviour
changes on purpose (the guard refuses more). Stores and images read as they
are.

### Security

- **The read-only guard refuses a quoted routine name.** ``SELECT
  `other-project.ds.fn`(1)`` reached BigQuery: the whole path is one quoted
  name, which the guard read as a built-in function. A persistent function
  can wrap a read of any table, and a remote one sends its arguments out.
  No built-in needs backticks, so a call whose name has a quoted part is
  refused (`refused_by_guard`); `fuzz_guard` checks that none is accepted.
- **Warehouse text is one bounded line of evidence.** A column's minimum,
  maximum and top values, an existing table description, a check's result
  cells and a warehouse error went into the draft and judge prompts as they
  were: a cell holding a line break could write a line of its own there
  (`#3 -> HOLDS [tests existing]`), and a megabyte cell was sent whole,
  twice a round. Each is now one line, cut at 120 characters (300 for an
  error, 1,024 for a description).
- **A judge cannot audit with a claim of its own.** A follow-up check that
  said `"tests_existing": true` was believed, so a judge could flag, and
  with `--apply --correct` replace, a description on a claim that was never
  quoted from it. Only a draft's quoted statement is an audit.
- **Python: the `sql=` file is private and always removed.** It was written
  with default permissions under a guessable name, and stayed behind when
  an option was invalid and on every `describe_offline` call. It is created
  new, owner-only, and removed on every path.
- Lockfiles: url 2.5.9 (RUSTSEC-2026-0592) and rustix 1.1.6
  (RUSTSEC-2026-0486) in all three, which the weekly audit had been failing
  on since 23 November.

### Fixed

- **A long flat chain no longer overflows the stack.** `a OR b OR ...`,
  `x + 1 + 1 ...`, `SELECT ... UNION ALL SELECT ...` and `t JOIN u JOIN v`
  are trees as deep as they are long, and binding, fingerprinting, lineage
  and emitting recurse along them. On a 2 MiB thread (any spawned thread,
  any async worker, the Python binding) an unoptimised build aborted
  between 500 and 600 terms and an optimised one between 1,500 and 2,000:
  the whole process, with nothing to catch. The parser now measures the
  height of what it parses (`Ast::height`); a tall statement is walked on a
  stack sized for it (`base::stack::deep`), and one past 4,096 links
  (1,024 for model-written SQL) is a parse error, `nesting too deep`.
  Statements of ordinary height run where they did, at no cost.
- **A consumer of two described columns keeps both.** With `--downstream`,
  a column outside the described tables that reads two of them was recorded
  once per column, each record replacing the last: it kept one edge, and
  lost the weights and exact-copy marks it had. Consumers are gathered over
  the whole save and recorded once.
- **Checks answer for themselves.**
  - Aggregates were merged ignoring letter case and with whitespace
    collapsed, inside string literals too: a check on `'y'` was given the
    count for `'Y'`, and `'a  b'` was sent as `'a b'`. Text with a literal
    is compared exactly and sent as written.
  - When the first aggregate of a table failed at run time, every other
    check of that table was reported `NULL`.
  - A check disputed in one round stayed disputed after the judge agreed in
    the next, and its warning was repeated each round.
  - `--sql FILE` ending in `;` or a `--` comment broke every check of the
    query (`FROM (SELECT ...;)`).
- **A column named like a date part is the column.** `MAX(date)`,
  `SUM(year)`, `DATE_TRUNC(date, MONTH)`, `FORMAT_DATE('%Y', date)` bound
  the name as a date part before looking for a column: no lineage, no type,
  no grouping check, and a false "partition filter required" on a table
  partitioned by `date`. A name is a date part only where the function
  takes one.
- **Canonical SQL keeps what a name navigates.** `s.x` through a CTE or a
  subquery was written `s`; `c.s.x` as `t1.sc.s.x`; `j.a` into a JSON column
  as `j`; `u.a.b` on a table the catalog does not hold as `t0.b`.
- **Fingerprints tell more queries apart.** `j.a` and `j.b`, `s.x` and `s.y`
  below a derived column, `FROM a` and `FROM b` for two CTEs, and two
  tables the catalog does not hold, each had one fingerprint, and the
  engine runs one candidate per fingerprint. Fingerprints of statements
  that read a CTE or an uncatalogued table change; the rest do not.
- **Throttles are not refusals.** BigQuery sends `rateLimitExceeded` as
  403: it was reported `no_access` and never retried. It is now the 429 it
  means. `quotaExceeded`, `resourcesExceeded` and `responseTooLarge` are no
  longer "access denied" or "invalid SQL" (which sent them to the SQL
  repair loop).
- SQL: `r'\\'` (a raw string ending in a backslash pair) was read as
  unterminated; string escapes `\xHH`, `\uHHHH`, `\UHHHHHHHH`, `\ooo`,
  `\a \b \f \v` decoded to the letter after the backslash;
  `Script::merge_clauses` on an `UPDATE` sliced out of bounds; the
  backtracking budget was counted over a whole script and spent by sixteen
  `((SELECT ...) - 1)`, now per statement and 64.
- `Date::add_months` overflowed on a count near `i32::MAX` before its own
  check; a nested `FLOAT64` that is no number was written bare (`[NaN]`,
  not JSON); an OpenAI-compatible stream with `"error": null` in every
  chunk was taken as failed; `--budget-usd NaN` or a negative number was
  taken as zero.
- A describe-run's writer SQL budget was taken in characters and counted in
  bytes: with non-ASCII SQL it underflowed (a panic in an unoptimised
  build, every writer's SQL in the prompt otherwise).

### Performance

- A `USING` join looked its column up in every relation joined so far, to
  count them, where it needs two: binding 2,000 joins went from 105 ms to
  1.8 ms.
- A fingerprint counted the earlier scans of a table once per reference:
  now once per statement. 2,000 `UNION ALL` branches, 8.1 ms to 0.9 ms;
  2,000 joined tables, 4.2 ms to 1.2 ms. Names are lowered and hashed a
  block at a time, with the same digest.
- A project-wide describe run asked "is this table in scope" by scanning
  the list, for each table, read and producer, and a save scanned every
  table once per dataset: both are one pass and a set.
- `benches/tall_bench.rs` measures every walk at 250 and 2,000 links, and
  `bind_bench` times the fingerprint and the canonical text apart.
- On ordinary statements (the `candidate` bench, old and new binaries run
  in turn): parse and bind are within 1%; fingerprint with canonical text
  costs about 5% more (32.5 to 34.3 µs for eight statements), which is the
  field paths and CTE identities now hashed and written.

### Python

- The four `*_async` functions are stubbed as returning an awaitable, not
  as coroutines: they start when called and need a running loop, which the
  stubs now say.
- `bq_id`, `bq_path` and `dotted` take their argument as `name=`, as the
  stubs always said.
- Built on PyO3 0.30.

### Dependencies, build and CI

- uu-graph-r 0.6.2, uu-link-r 0.4.6, uu-objstore-r 0.4.3. crab-r uses
  link-r's scoring only, so link-r's refresh and redirect changes do not
  reach it. graph-r 0.6.2 reports damage in the middle of a store's log
  instead of cutting the log there; a describe store is a cache, so crab-r
  regenerates it as it does any damaged store.
- Development: criterion 0.8, proptest 1.12.
- CI checks all three lockfiles against the pinned siblings and builds the
  wheel and the fuzz targets `--locked`; the binding's lockfile, which the
  wheels are built from, was not checked. Jobs have timeouts, and a newer
  push to a pull request replaces the run in flight.
- A release publishes to crates.io only after the wheels and the sdist
  build and pass their smoke tests.
- The sibling checkout sends its token in a header for the clone alone,
  instead of leaving it in each sibling's `.git/config`.
- actions/checkout v5 and actions/setup-python v6 (Node 24).
- A fuzz target, `fuzz_tall`, over long and nested chains through every
  walk.

## 0.5.5

- **Fix: `search_catalog` answered nothing where matches were visible.** It
  asked the catalog for a page of `limit` entries (20 by default). The
  catalog ranks every match first and applies the caller's permissions to
  that page afterwards, and gives no next page for what it removed: where a
  caller may see a small share of a large catalog, the page was twenty
  entries they may not see, and the answer was empty. Against a catalog of
  some 150,000 entries, a keyword with eleven visible matches answered none
  at twenty a page and all eleven at a hundred or more; another needed five
  hundred. The one page read is now always the catalog's largest (1,000),
  which took the same time in every measurement, and `limit` is applied to
  what comes back. `truncated` is unchanged: more matched than are returned.
- **What is kept is still the limit.** Entries past `limit` are stepped
  over as the response is scanned and never built, so an answer holds at
  most `limit` entries of the fixed members whatever the page held. The
  response cap stays 4 MiB (a full page measured about 1.2 MiB).
- No API change; the guard's rule is unchanged.

## 0.5.4

- **`search_catalog`: tables and views by keyword.** One
  `searchEntries` request to the Dataplex Universal Catalog, in the `global`
  location of the project the caller names, with the caller's own
  credential (`access_token=` as given; otherwise Application Default
  Credentials, the metadata server forbidden unless asked for). The text is
  sent with `system=bigquery (type=table OR type=view)` after it, grouped
  first when it uses `OR`, so an answer holds tables and views and nothing
  from another system. One page: at most `limit` entries (default 20, at
  most 100), with `truncated` set when more matched. The catalog applies
  the caller's permissions, so an answer never holds what the caller may
  not see.
- **A fixed shape.** Each entry keeps `name` (`project.dataset.table`),
  `project`, `type`, `system`, `location`, `display_name`, `description`
  (cut at 300 characters), `fqn`, `resource`, `updated` and `entry`, each
  when the catalog gave it. Aspects, labels and every other member are
  dropped.
- **One more route under the guard, and only that one.** `MetadataGuard`
  allows `POST dataplex.googleapis.com/v1/projects/{project}/locations/global:searchEntries`
  with `query` and, at most once each, `pageSize` and `orderBy`. Another
  location, another method on that host, a repeated parameter, or `scope`,
  `pageToken` or any other parameter is refused. The arguments and the
  guard are checked before a credential is looked for.
- **Typed failures.** `SearchError` with a `Failure`: `no_credentials`,
  `expired`, `no_access`, `not_found`, `invalid_query`, `timeout`,
  `unreachable`, `refused_by_guard`. Its message is fixed text or the
  transport's own: never the token, never the catalog's response body.
- Python: `search_catalog` and `search_catalog_async` return a
  `CatalogEntries` list of dicts with `truncated`; unusable arguments raise
  `ValueError`, everything else `SearchError` with a `.reason`.
- A fuzz target, `fuzz_search`, over the response reader and the URL
  builder.

## 0.5.3

- Security: every lockfile (crate, Python binding, fuzz) refreshed to
  patched releases. The PyPI wheels are built from these.
  - rustls-webpki 0.103.16 and webpki-roots 1.0.11 (RUSTSEC-2026-0382,
    -0381): certificate paths through the distrusted emSign intermediates,
    whose private keys are public, are rejected. This is the TLS stack the
    model-server and objstore-r HTTP clients use.
  - zstd 0.13.4, zstd-safe 7.4.0 and zstd-sys 2.1.2 (RUSTSEC-2026-0391,
    -0398, -0403, -0410, plus the unsound notices RUSTSEC-2026-0395 to
    -0397 and -0399 to -0406).
- Requires the sibling patch releases carrying the same refresh: uu-graph-r
  0.6.1, uu-link-r 0.4.5 and uu-objstore-r 0.4.2 (from 0.6.0, 0.4.4 and
  0.4.1). The sibling pins move with them.
- The Security workflow fails only on vulnerabilities. Unmaintained and
  unsound advisories and yanked crates are reported as warnings on the run
  instead of failing it.
- No API or behaviour change.

## 0.5.2

- **Fix: structured output on strict OpenAI-compatible servers.** The JSON
  schemas the crate sends as `response_format` (`describe`'s draft and judge
  replies, the engine's table-linking reply) were built for Vertex AI's
  schema subset: open objects and optional fields. Sent with
  `"strict": true`, a server that enforces OpenAI's strict structured-output
  rules refused every one with `400 Invalid schema for response_format
  'output': ... 'additionalProperties' is required to be supplied and to be
  false`, so `describe` drafted nothing through it.
- **Strict by construction, in one place.** `llm::strict::write_strict`
  rewrites a schema as it is serialised: every object node, at every depth,
  gets `"additionalProperties": false` and `required` listing every
  property; a property that was optional becomes nullable (`[type, "null"]`,
  with `null` added to an `enum`, or `anyOf` with `{"type": "null"}` when
  the node has no `type`); sub-schemas are walked through `properties`,
  `items`, `anyOf` / `oneOf` / `allOf`, `prefixItems` and `$defs`. The
  OpenAI backend applies it to every schema it sends, so a schema built
  anywhere, now or later, reaches the wire compliant. The rewrite borrows
  the source text, is idempotent, and refuses rather than sends text that
  is not one JSON document, an object with a duplicate key (parsers differ
  on which one wins) or a `properties` that is not an object. The reply parsers already read `null` as absent. Requests
  stay unary unless `--openai-stream` is given.
- The Vertex AI backend is unchanged: its native `responseSchema` has no
  strict mode and accepts optional fields.
- Tests: a property test over arbitrary column names and check ids that
  every schema the crate can send comes out strict (closed objects,
  `required` equal to the property keys), idempotent, and with every enum
  value kept; the schemas as built are shown non-compliant; an offline
  gateway that refuses non-strict schemas with OpenAI's 400 runs a whole
  `describe` (draft and judge) and parses replies that use `null` for every
  optional field; a live check of the real draft and judge schemas against
  an OpenAI-compatible server; a fuzz target (`fuzz_strict`): arbitrary
  text gives an error or valid JSON that is its own rewrite.

## 0.5.1

- **`exec::query` and Python `crab_r.query` / `query_async`: one guarded,
  read-only query.** The `MetadataGuard`'s `check_query` is the only gate,
  asked before a credential is touched and again by the transport for the
  body it sends: a statement reading a table outside `INFORMATION_SCHEMA`,
  `__TABLES__` and the graph datasets (default `ops`, `infra`; a
  `project.dataset` entry scopes one to a project) is refused with nothing
  sent. The run is `Warehouse::run` over objstore-r's client under the
  guard, with `maximumBytesBilled` (default 1 GiB), a row cap (default
  1,000) and a timeout (default 30 s); the job's own results are read
  through the `Tracked` transport, only as many rows as are still wanted.
- **Rows are plain data with an explicit cut.** Python gets a `QueryRows`
  list of dicts of str, int, float, bool and None (TIMESTAMP as ISO 8601
  UTC, DATE/DATETIME/TIME as ISO 8601, NUMERIC as exact decimal text, BYTES
  as base64, STRUCT/ARRAY/JSON as compact JSON text). `budget_tokens` keeps
  whole rows, in order, that fit (about four bytes a token, each row
  measured as compact JSON); `truncated` is set when the row cap or the
  budget cut any, beside `total_rows`, `bytes_processed`, `bytes_billed` and
  `cache_hit`.
- **Every failure is typed.** One `QueryError` (a `CrabError`) with
  `.reason`: `refused_by_guard`, `no_credentials`, `expired`, `no_access`,
  `not_found`, `bytes_limit`, `invalid_query`, `timeout`, `unreachable`. Its
  text never holds the credential: a message BigQuery wrote has the token
  it was sent removed. Credentials follow `table_meta`: `access_token=` as
  given, else discovery with the metadata server forbidden unless
  `metadata_server=True`.
- **The GIL is released and the process-wide runtime shared**; cancelling
  `query_async` drops the request.
- `exec::Error::Unauthenticated` (a 401) is told apart from `Denied` (a
  403). `MetadataGuard::with_own_jobs`. `BigQueryConfig::location` may be
  empty, leaving the job's placement to BigQuery.
- Tests: decoding and error mapping (unit); generated SQL through the
  query path, never reaching a stub BigQuery when it reads a forbidden
  table (property); `jobs.query` + `getQueryResults` against a stub with
  long polls, paging, truncation and cancellation (integration); counted
  requests and budgets, the GIL released, one runtime (performance); a
  decoy metadata server never asked and an echoing server never leaking
  the token into an error (security). The binding gains a `testing`
  feature (`_set_test_origin`) for its stub tests; CI builds it for
  pytest.

## 0.5.0

- **Built on uu-objstore-r 0.4.0 and uu-link-r 0.4.4** (graph-r 0.6.0 as
  before). objstore-r 0.4 gives the request-policy generic `http::Client<T,
  P: RequestPolicy>`, `Adc::from_access_token` and `MetadataPolicy::Forbid`.
- **`sql::refs::referenced_tables`: the one answer to "which tables does this
  SQL read".** A scoped walk of the parse tree: a CTE is visible where
  BigQuery sees it (after its own body in a plain `WITH`, anywhere in its
  `WITH RECURSIVE`, never outside the query that declares it), a path from
  a range variable in scope is an array scan, `INFORMATION_SCHEMA` views and
  `__TABLES__` are told apart, and a read the walk could not place is
  reported. The describe pipeline's upstream expansion rests on it.
- **`exec::guard::MetadataGuard`, the request policy for metadata reads.**
  Only `tables.get?view=BASIC`, `datasets.get`, `jobs.query`, the results of
  jobs this process issued (`OwnJobs`, recorded by the `Tracked`
  transport) and Dataplex lineage reads. Every query body (objstore-r hands
  each one to `check_query`) must be one query statement whose every read is
  an `INFORMATION_SCHEMA` view, a meta-table, or a table in the graph
  datasets (default `infra` and `ops`). DML, DDL, scripts, several
  statements, `EXTERNAL_QUERY`, functions outside the built-in namespaces,
  unqualified names (they would resolve against a request's
  `defaultDataset`), array paths and unplaceable reads are refused.
- **`exec::table_meta`: exact metadata, many tables at once, typed
  outcomes.** One `tables.get?view=BASIC` per table, all in flight together
  (twenty tables in about one round trip). Each table is `ok`, `no_access`,
  `not_found`, `no_credentials`, `expired`, `unreachable` or
  `invalid_name`; a batch never fails and nothing is repeated on a 4xx. The
  schema is BigQuery's own bytes, spliced: `omit_columns` removed, at most
  2,000 columns, 15 levels and 1,000-character descriptions, with policy
  tags, collation, defaults and unknown members kept. `MetaClient` binds it
  to the caller's credential under the guard.
- **`describe::offline`: drafting from supplied metadata with no Google
  client.** The `Offline` warehouse refuses every query and answers table
  reads from the supplied metadata and the store; the store's column
  lineage is the lineage source (pass-through and renamed columns inherit);
  a view's SQL is its producer; unchanged tables are reused.
  `app::run_offline` drives it with an OpenAI-compatible model whose client
  (`ModelOnly`) reaches only the model's host, never a Google one, and
  refuses `--apply`, `--publish` and `--lineage-location`.
- **Credentials are the caller's.** `app::Credentials`: a supplied token is
  used as is (nothing discovered, the metadata server never asked), else
  discovery, with the metadata server forbidden under
  `--no-metadata-server`. `app::pull` takes them.
- **Identity follows the spec shared with pulumi-rs-yaml
  (`sql_lineage::ids`).** `BqName` and every store key lowercase the
  project, accept a domain-scoped `example.com:proj` in every spelling, and
  drop a table's `$partition` decorator; `tests/data/ids_conformance.tsv`
  holds the shared id strings. A store keyed by the old spelling (a project
  with capitals) is regenerated through the lifecycle, and lookups answer
  `regenerate_needed` until then.
- **`producers::jobs_projection_sql`: the one `INFORMATION_SCHEMA.JOBS`
  projection.** Per query job: its resource key
  (`//bigquery.googleapis.com/projects/P/locations/L/jobs/J`), ids, state,
  times, error reason and message, labels, destination and referenced
  tables, the SQL and its shape, and a fingerprint of the principal (never
  the address). `jobs_query` reads through it byte for byte, so the
  `ops.observed_lineage` / `ops.runs` views generated from it cannot drift.
  With `JobsConfig::ops_dataset`, discovery reads a project's
  `observed_lineage` view and falls back to JOBS.
- **Regeneration around a store another process maps (Windows, os error
  1224).** `lifecycle::open_or_regenerate` now returns `Opened`: a data file
  that cannot be deleted is renamed aside to a temporary the next
  regeneration deletes, and the store is built fresh; when the rename is
  refused too it is a soft `RegeneratePending`, never an error (ingest
  reports `"regenerate_pending"`, `prune` returns `Regen`).
- **Lookups within a token budget.** `app::lookup_within` answers inside a
  graph-r `TokenBudget` (whole lines, then `truncated: N more lines`); a new
  `search` lookup is graph-r's ranked, budgeted query.
- **Python.** One lazily created process-wide multi-thread runtime replaces
  a runtime per call. New `table_meta`, `table_meta_async`,
  `describe_offline`, `describe_offline_async`, `jobs_projection_sql`,
  `search`; every lookup takes `budget_tokens`; `describe` and `pull` take
  `access_token=` and, without it, forbid the metadata server unless
  `metadata_server=True` (**changed:** 0.4 fell through to it). The
  awaitables use `pyo3-async-runtimes` (+78 KB on the macOS arm64 wheel);
  cancelling one drops the run and its requests.

## 0.4.0

- **Built on uu-graph-r 0.6.0, uu-objstore-r 0.3.0 and uu-link-r 0.4.3.**
  graph-r 0.6 writes each transaction as one checksummed log record and
  replays whole records only, so a describe save or a lineage ingest cut
  short by a crash or a power cut is absent, never half there: the store is
  exactly what it was before the run (the crash-cut tests now assert that,
  at every cut point inside the record). A store written by crab-r 0.3.x is
  graph-r format 2; this release reads format 3, so the first writable open
  regenerates it (below) and lookups answer `regenerate_needed` until then.
  objstore-r 0.3 bounds `pull` and `--publish` transfers by stalls rather
  than sizes and resumes them after a dropped connection.
- **A store that cannot be read regenerates instead of erroring.** The store
  is a cache of what describe runs and lineage ingests found, so damage is
  rebuilt, not reported.
  - `describe::lifecycle::open_or_regenerate` is the one writable open of
    `describe`, `ingest` and `prune`. On graph-r's `Version`, `Corrupt` or
    `Format`, or a base or log that cannot be read, it deletes the store's
    own data files (`graph.base`, `graph.wal` and graph-r's temporaries of
    them, by name) under the commit lock and creates a fresh store. The run
    then records what it describes.
  - The describe report and the ingest result carry `"regenerated":
    true|false`; the run logs one `warning:` line, the Python package one
    warning on the `crab_r` logger.
  - `Locked` and `Busy` are not damage: nothing is deleted. A regeneration
    that finds the commit lock held waits for it, then refuses with
    `Locked`.
  - Refused with a typed error, nothing deleted, when the store directory or
    one of its own files is a symbolic link or not a regular file. Nothing
    else in the directory is touched. The lock files stay: they hold no
    data, and replacing one a waiter holds open would let two writers hold
    the lock at once.
- **Lookups never error on a damaged store.** `table`, `lookup`, `upstream`,
  `downstream` and `due` answer one line, `regenerate_needed: nothing
  recorded; ...`, and succeed (exit 0). `lifecycle::regenerate_needed(dir)`
  and Python's `crab_r.regenerate_needed(store)` ask directly. A missing
  store is still an error. `pull` into a damaged replica regenerates it by a
  full pull.
- **TTL prune.** `lifecycle::prune(dir, max_age_days)`, `crab-describe prune
  DIR DAYS` and `crab_r.prune(store, max_age_days)` remove the table subtrees
  (the table, its columns, their attributes and edges) no describe, reuse or
  ingest has written or touched since the cutoff. The datasets that held them
  and the root are rewritten, a dataset left empty is dropped, and lineage
  edges into a removed column are dropped. One transaction, then one
  compaction, however many tables go; nothing that old writes nothing.
  Pinned nodes, and tables with a pinned column, are never pruned.
- New tests: every damage to either data file (garbage, truncated, bit-flipped
  header, wrong version, empty base) regenerates on the describe and ingest
  paths and answers "nothing recorded" on every lookup; a locked or busy
  store keeps its bytes; links and non-files are refused with their targets
  untouched; prune removes exactly the stale subtrees, counted as one
  transaction and one compaction for 1, 7 and 64 tables. Fuzz target
  `fuzz_store`: arbitrary bytes as both data files through every lookup and
  the regenerating open.

## 0.3.1

- **Built on uu-graph-r 0.5.1**, whose commit lock is fair: a writer
  committing back to back no longer starves the others. Beside a busy
  writer, a describe save or a lineage ingest could otherwise wait seconds
  and be refused with `Locked` after spending its model budget.
- Fixed: a save cut short (a crash or power cut mid-append keeps a prefix of
  the transaction's log frames) could leave a table offered for reuse as a
  mixture of two runs: the new table record with the old key and the old
  columns. The next describe trusted it and the missing columns never came
  back. A table's key, which is what makes its record reusable, is now
  written last, and an earlier record loses its key first, so a cut anywhere
  leaves the previous complete record or none, and the next run re-describes
  it.
- New tests: a save and an ingest cut at every frame boundary and inside
  every frame read cleanly, never offer a partial record, and heal to
  exactly the uninterrupted store; separate processes saving, ingesting and
  reading through forced compactions lose nothing; writers killed mid-run
  cost the others nothing. All fail on the 0.2.x write paths.

## 0.3.0

- **Built on uu-graph-r 0.5.0, uu-link-r 0.4.2 and uu-objstore-r 0.2.4.** The
  embedded store core takes its writer lock per commit instead of for a
  writable handle's life, so several processes can write one describe store
  at once. The public API names graph-r 0.5 types, hence the minor bump.
- Fixed for that: a describe's save and a static-lineage ingest each read the
  store, then replaced whole containment edge sets from what they read. With
  writers no longer excluded, a writer whose view predated another's commit
  overwrote it: eight concurrent saves into three datasets left one dataset
  linked. Both now run as one graph-r transaction, reading under the commit
  lock, so a concurrent writer is built on, never overwritten. A save or
  ingest with nothing new still writes nothing.
- A store is opened with graph-r's race-safe `open_or_create`; checking for
  the base file and then creating it let one of several racing creators lose
  its first save.

## 0.2.3

- Fixed: `ingest_lineage` kept the promise that a repeat of the same export
  writes nothing, except for a column derived from itself (`SET c = f(c)`,
  or one column named in both the `#c` and the path spelling). The store
  keeps no edge from a node to itself, so the staged edge never read back
  and every repeat committed it again. A self-derivation is now skipped
  when the plan is built: it adds no lineage.

## 0.2.2

- **Built on uu-graph-r 0.4.2 and uu-objstore-r 0.2.3.** The store core this crate
  embeds now refuses an attribute set larger than one log record before staging
  it; in 0.4.0–0.4.1 such a set committed, then the next writable open truncated
  the log there and lost that commit and every later one. The dependency floors
  rise to match, so no build of this crate links the earlier core.
- **An OpenAI-compatible model for `describe`**: `--openai-url https://host/v1`
  (`/chat/completions` appended) and `--openai-model M` replace Vertex AI with
  any OpenAI-compatible chat-completions server; BigQuery and Dataplex stay on
  ADC. Python: `crab_r.describe(..., openai_url=..., openai_model=...)`.
- The key is read only from the environment variable `--openai-key-env`
  names (default `OPENAI_API_KEY`) — never from the command line, which other
  processes can read and which this command echoes in its errors. A missing
  or empty variable is an error naming the variable. A URL carrying
  credentials, a query or a fragment is refused.
- Unary by default: an OpenAI-compatible gateway may refuse streamed
  structured output while serving it unary, and `n` candidates still share
  one request (one prefill). `--openai-stream` streams single-candidate
  requests. `--openai-context-tokens` (default 128000) and
  `--openai-max-output-tokens` (default 16384) set the limits.
- `--budget-usd` stays enforced: the price comes from
  `--price-input-usd-per-mtok` and `--price-output-usd-per-mtok`, or from the
  public list price of `gpt-4o`, `gpt-4o-mini`, `gpt-4.1`, `gpt-4.1-mini` or
  `gpt-4.1-nano` (named in the run log). Any other model without both flags
  refuses to start rather than run with an inert budget.
- Options that would be ignored are refused instead: `--openai-*` and
  `--price-*` without `--openai-url`; `--vertex-project`,
  `--vertex-location` and `--model` with it.
- The `cli` feature (and so the Python wheel) now includes `openai`.
- **Static lineage into a store**: `crab_r.ingest_lineage(store, nodes,
  edges)` (Rust: `describe::ingest`) takes a deployment program's SQL lineage
  export as it is emitted — `bq://` ids, `contains`, `derives_from` and
  `column_derives_from` edges — and writes the nodes a describe run keys, so
  `table`, `lookup`, `upstream` and `downstream` answer for declared tables
  offline. It only adds (a recorded description, type or edge is kept),
  writes in one commit or none, and a repeat of the same export writes
  nothing. Kinds and relationships crab-r does not model are counted by name
  in `skipped`; unusable entries are listed in `rejected` by position and
  never repeated.
- A later `describe` enriches the same nodes and keeps what was declared:
  the static mark (attribute 16, the declaring resource) and the declared
  `Derives` edges survive beside what the run traced. A declared node carries
  no incremental key, so its first describe does the work in full.
- **One BigQuery name, three spellings**: `bq://p/d/t#column` (the export's
  ids), `bq://p/d/t/column` (a path form for stores whose url
  canonicalisation drops a `#fragment`, which would collapse a column onto
  its table) and `p.d.t.column`. `base::key::BqName` parses any of them;
  Python: `bq_id`, `bq_path`, `dotted`. A component with a dot, quote,
  backtick, slash, whitespace or control character is refused, not guessed.
- Lookups take `bq://` names in either form, and `upstream` / `downstream`
  of a table name walk table-level lineage.

## 0.2.1

- Security: every lockfile (crate, Python binding, fuzz) refreshed to
  patched releases, among them rustls 0.23.46 (RUSTSEC-2026-0346, -0347,
  -0348, -0349) and the earlier rustls and quinn-proto fixes
  (RUSTSEC-2026-0285, -0338 to -0342). The PyPI wheels are built from these.
- Builds against uu-graph-r 0.4.1, uu-objstore-r 0.2.1 and uu-link-r 0.4.1.
- New Security workflow: a weekly advisory audit of all three lockfiles.

## 0.2.0

- **One crate, `uu-crab-r`** (`use crab_r::...`), on crates.io and docs.rs;
  the former workspace crates are its modules (`crab_sql` → `crab_r::sql`,
  `crab_describe` → `crab_r::describe`, `crab_core` → `crab_r::base`, ...).
- **Describe any scope**: projects (one metadata pass per region), datasets,
  tables (`--upstream N` describes what they read too), and SQL text — with
  `--target` as that table's producer, or alone as a virtual table whose
  checks run over the query itself (columns from a free dry run).
- **State in a graph-r store** (`--store`), published through objstore-r's
  graph-r mirror (`--publish gs://…`), with `pull` and local lookups
  (`table`, `lookup`, `upstream`, `downstream`, `due`). An unchanged rerun
  reuses every table at $0 in model spend.
- **Python**: `pip install uu-crab-r` (`import crab_r`): the same command as
  functions.
- Shared machinery comes from the sibling libraries rather than local
  copies: tokenizer, token estimate and hashing (graph-r), Google error
  envelopes, SSE, `join_all` and retry policy (objstore-r), BM25 formula
  (link-r).
- Fixed: check byte caps allow BigQuery's 10 MiB minimum per table read;
  Dataplex-only lineage treats filter columns as row conditions; a
  backtick-quoted `UPDATE … FROM` table now traces.

## 0.1.0

BigQuery metadata, lineage and text-to-SQL library (initial version).
