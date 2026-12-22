# stophammer-parser Agent Guidelines

A declarative RSS and Podcast XML extraction engine. A rule declares where a
value is in the document, how to transform it, and which field receives it.
No network, no database, no async. The input is one XML string.

Follow the `project-baseline` skill. It holds the shared working rules.

`stophammer/docs/adr/` owns every decision that shapes this crate.
`stophammer/docs/adr/README.md` is the index. musicindex ADR 0093 R-FEED-1
to R-FEED-4 (`~/build/musicindex/docs/adr/`) make this crate the suite
parser for Podcasting 2.0 feeds.

The crate has four users: `stophammer-crawler`, `stophammer`, HitIt and
musicindex-lib (its `api`, `feed` and `fetch` crates). The crawler uses it by
path. The other three use it as a Git dependency at a fixed revision
(musicindex ADR 0093 R-FEED-1 item 2). A change to the public types or to a
read rule can change these users, so tell the orchestrator session about
each such change.

## Where The Work Stands

2026-09-25: `stophammer` ADR 0052 task 004 is complete. `IngestFeedData` has
`new_feed_url` from the channel `itunes:new-feed-url`, and `locked` and
`locked_owner` from the channel `podcast:locked`. Three rules in
`src/profile.rs` fill them. `stophammer-crawler` builds against this crate by
path, so the two commits go together.

`stophammer` ADR 0043 is Accepted, and this crate carries it. `FeedField::LastBuildDate` holds `lastBuildDate`, and
no rule lets that element supply a release date. `src/profile.rs:165` is the
rule.

`stophammer` ADR 0093 is Accepted, and this crate carries it. A live item
reads each `podcast:contentLink` child element into a `content_link` link with
a label. `content_link` is the first `href`. It is not the enclosure URL.

`stophammer` ADR 0098 is Accepted, and this crate carries its §1 to §3. Each
payment route and each value time split has the `value_type`, the
`value_method` and the `block_index` of its `podcast:value` block.
`RouteType::Other` holds each recipient `type` that is not `node` or
`lnaddress`.

musicindex ADR 0093 R-FEED-2 to R-FEED-4 are in this crate.

- `FeedParser::read` gives `FeedValues` with no required-field check.
  `check::required_fields` is the stophammer check. `FeedParser::parse` is
  `read` followed by that check, so the crawler sees no change.
- Each payment route has `type_text`, `split_text` and `fee_text` adjacent to
  the parsed form. `FeeReading` holds the `fee` rule, and
  `IngestPaymentRoute::fee_warning` gives its warning.
- The parsed form keeps its defaults in `read`: a missing `type` gives
  `RouteType::Node`, and a missing `split` gives 0. The text field is `None`,
  so an app can apply its own rule. This is the stophammer selection of
  R-FEED-2 item 3 for R-FEED-4 item 2.
- `tests/adr0093_feed_read_tests.rs` holds the tests of R-FEED-2 to R-FEED-4.
- `src/web_link.rs` holds `web_url_or_none` and `web_link_for_read`, the read
  rules of `stophammer` ADR 0054 §4 and §4a (R-FEED-1 item 4). The parse
  output stays raw. An app calls these functions when it shows or writes a
  link. `tests/web_link.rs` holds their tests.
- `IngestValueTimeSplit::remote_feed_url` keeps the `feedUrl` text of the
  `podcast:remoteItem` of a remote split (R-FEED-1 item 4). The test is
  `remote_split_keeps_its_feed_url` in `tests/value_time_split.rs`.
- `IngestFeedData::feed_value_blocks`, `IngestTrackData::value_blocks` and
  `IngestLiveItemData::value_blocks` give each `podcast:value` block, also a
  block with no recipients. A reader then sees an item block with empty
  `payment_routes`, and does not use the channel block (R-TAG-6 item 1).
  `block_index` joins a block to its routes. The tests are in
  `tests/value_blocks.rs`. Orchestrator choice 2026-11-23, the recommended
  option of three. The operator can change it.
- `IngestAlternateEnclosure::sources` holds each `podcast:source` `uri` of
  a `podcast:alternateEnclosure`, in the sequence of the feed. `url` is the
  first `http` or `https` source, else the `url` attribute. Orchestrator
  choice 2026-11-23, for musicindex ADR 0095. The tests are in
  `tests/alternate_enclosure.rs`.
- The parser gives each image source as its own value, for musicindex ADR
  0096 R-IMAGE-1. `FeedValues` has `itunes_image_url` and `rss_image_url`.
  `IngestTrackData` has `itunes_image_url`, `podcast_images` (each
  `podcast:image` with `href` and `purpose`) and `podcast_images_srcset`
  (each `srcset` candidate with its `width`). `image_url` does not change,
  and the parser does not select an image. The tests are in
  `tests/image_sources.rs`. The stophammer session selected the field names
  on 2026-11-23, from a musicindex-lib proposal.
- `IngestTrackData::itunes_author_name` holds the item `itunes:author`
  only, for musicindex ADR 0124 R-PRIVATE-4 item 3. The RSS `author` and
  the channel author do not fill it. `author_name` does not change. The
  tests are in `tests/item_author.rs`. The orchestrator asked for it on
  2026-12-07.
- `IngestTrackData::chapters_url` and `chapters_type` hold the `url` and
  `type` attributes of the first item `podcast:chapters`, for musicindex ADR
  0134 R-PAIRS-3 item 6. The parser does not fetch the chapters file. The
  tests are in `tests/chapters.rs`. The orchestrator asked for it on
  2026-12-09.
- `parse_duration` gives `None` when the value is not in the range of `i64`
  seconds. The test is `overflow_gives_none` in `src/duration.rs`.
- `FeedValues::podroll` holds the `podcast:remoteItem` children of each
  channel `podcast:podroll`, for stophammer ADR 0107 §1. The entries are not
  in `remote_items`, and they have their own positions. The tests are in
  `tests/podroll.rs`.
- `FeedValues::remote_items_without_feed_guid` counts the
  `podcast:remoteItem` elements of the channel that have no `feedGuid`, or an
  empty one. The parser keeps none of these elements, so the count is the
  warning for a caller. The field is not in the serialized form. The tests
  are in `tests/remote_item_without_feed_guid.rs`. The orchestrator asked for
  it on 2026-12-22.
- `decode_entities` in `src/html.rs` reads each `&` separately, so a bare `&`
  does not hide the entity after it. The test is
  `bare_ampersand_does_not_hide_the_next_entity`.
- `src/depth.rs` refuses a document with more than `MAX_ELEMENT_DEPTH` (100)
  element levels before each XML parse, because a parse of a very deep
  document stops the process with a stack overflow. `parse`, `read` and
  `extract_podcast_namespace` give an error for which
  `ParseError::is_too_deep` and `is_xml` are `true`. The tests are in
  `tests/deep_document.rs` and `src/depth.rs`. The orchestrator asked for it
  on 2026-12-22.
- The parser reads person feeds, for `stophammer` ADR 0130 Phase 1 and
  musicindex ADR 0144. `classify` gives `MediumClass::Person`. `IngestPerson`
  has `feed_guid` and `feed_url` (half A of a credit link), and
  `IngestRemoteFeedRef` has `role` and `group_name` (half B). The tests are
  in `tests/person_feeds.rs`. No release holds it.
- `date::parse_date` also reads an ISO 8601 time whose offset has no colon,
  for example `2026-12-17T19:00:59-0500`. A `podcast:liveItem` with such a
  `start` or `end` then keeps its times. The tests are in `src/date.rs` and
  `tests/live_item_times.rs`. Operator choice 2026-12-17: this is a defect
  correction, so it has no ADR. No release holds it.
- The variant `MediumClass::Person` breaks an exhaustive `match` on
  `MediumClass` in a user that takes this revision.

`stophammer` ADR 0110 §1.1 and §8.2 are in this crate (`0ccee57`). The
module `medium_group` maps each `podcast:medium` value to a group:
`MediumGroup` (`music`, `podcast`), `classify` (a group, a publisher feed,
no group, or no tag), `Admission` (`open`, `list`, or a different value) and
`node_mediums_or_default`. The serde parts are behind the feature `serde`,
and the node uses the crate with that feature.

## What Is True Here

- **The engine keeps the first value.** `src/engine.rs:120` and `:393` hold
  `if ... is_set(field) { continue; }`. A later rule is a fallback and cannot
  replace an earlier value. Rule sequence is meaning, not style.
- **Add a rule, not a branch.** `src/profile.rs` declares the rule set.
  `src/engine.rs` applies it. A new element needs a rule.
- **Keep the source.** Never discard a raw value because a heuristic prefers
  another. `podcast_namespace` keeps the tags with no typed field yet.
- Lints are `[lints.clippy] pedantic = "deny"` and nothing more.
- Tests live in `tests/`, with samples in `tests/fixtures/`.

## Commits

`git@github.com:InTheMorning/stophammer-parser.git`. `stophammer-crawler`
depends on this crate by path, so run its gate too.
