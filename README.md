# stophammer-parser

`stophammer-parser` reads one RSS feed and gives its values as Rust types.
It reads RSS 2.0, the iTunes namespace and the Podcast Namespace 1.0.
It has no network access, no database and no async code. The input is one XML string.

These programs use the crate:

- [stophammer-crawler](https://github.com/InTheMorning/stophammer-crawler) reads it from the directory `../stophammer-parser`.
- The [stophammer](https://github.com/InTheMorning/stophammer) node reads it as a Git dependency at a fixed revision. It uses the module `medium_group`.
- HitIt reads it as a Git dependency at a fixed revision.

## How It Works

A rule tells where a value is in the document, how to change it, and which field gets it.
`src/profile.rs` declares the rules. `src/engine.rs` applies them.
The first rule that sets a field wins. A subsequent rule for the same field is a fallback.

The parser keeps each raw value. It does not select one value because a heuristic prefers it.
`podcast_namespace` keeps each Podcast Namespace tag, also a tag with no typed field.

## Use The Library

```rust
use stophammer_parser::profile;

let parser = profile::stophammer();
let feed = parser.parse(xml)?;
println!("{} has {} items", feed.title, feed.tracks.len());
```

The parser has two entry points:

- `FeedParser::read` gives `FeedValues`, with no check of the required fields.
- `FeedParser::parse` gives `IngestFeedData`. It calls `read` and then `check::required_fields`.

`check::required_fields` is the stophammer check:

- The feed needs a title and a feed GUID. Without them, `parse` gives a `ParseError`.
- The check removes an item with no GUID or no title.
- The check removes a live item with no GUID, no title or no status.

An app with a different rule calls `read` and applies its own check.

Other public functions:

- `web_url_or_none` and `web_link_for_read` make a stored link safe to show. The parse output keeps the raw link.
- `medium_group::classify` maps a `podcast:medium` value to a group of the node.
- `parse_date` and `parse_duration` read the date and duration formats of a feed.

## Use The Command

The binary `stophammer-parse` reads RSS XML from standard input.
It writes `IngestFeedData` as JSON to standard output.

```bash
cargo run --bin stophammer-parse < feed.xml
```

`--phases` selects the groups of tag rules, for example `--phases rss2,itunes,1`.
The parser reads some tags in each run, for example the feed links, the transcripts and the alternate enclosures.
The names are `rss2core` (or `rss2`), `itunes`, `phase1` to `phase6` (or `1` to `6`) and `pending`.

| Exit status | Meaning |
|---|---|
| `0` | The feed was parsed. |
| `1` | A parse error. The command writes a JSON error object to standard error. |
| `2` | No input, or a read error. |

## Features

| Feature | Default | Purpose |
|---|---|---|
| `serde` | On | Adds `Serialize` and `Deserialize` to the types. The command needs it. |

## Development

```bash
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt -- --check
```

Tests are in `tests/`. Sample feeds are in `tests/fixtures/`.
A change to a public type or a read rule can change the crawler and HitIt.
Run the crawler tests after each change.

The decisions that shape this crate are in the stophammer repository, in `docs/adr/`.

## License

The license of the code is the GNU Affero General Public License version 3
only, in [LICENSE](LICENSE). [LICENSE-EXCEPTION](LICENSE-EXCEPTION) adds a
permission in agreement with section 7 of that license. It lets a person
convey the code through an app store, if the source is also public. musicindex
ADR 0115 owns this permission.
