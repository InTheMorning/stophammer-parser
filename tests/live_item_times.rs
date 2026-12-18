//! Tests for the `start` and `end` times of a `podcast:liveItem` whose offset
//! has no colon.

use stophammer_parser::profile;

/// The live item times of the Homegrown Hits feed
/// (`https://feed.homegrownhits.xyz/feed.xml`) on 2026-12-17.
const HOMEGROWN_HITS_LIVE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:podcast="https://podcastindex.org/namespace/1.0">
  <channel>
    <title>Homegrown Hits</title>
    <podcast:guid>ac746d09-7c3b-5bcd-b28a-f12d6456ca8f</podcast:guid>
    <podcast:medium>music</podcast:medium>
    <podcast:liveItem status="pending" start="2026-12-17T19:00:59-0500" end="2026-12-18T12:00:00-0500">
      <title>Homegrown Hits live</title>
      <guid>homegrownhits-163</guid>
      <enclosure url="https://example.com/live.mp3" type="audio/mpeg" length="0"/>
    </podcast:liveItem>
  </channel>
</rss>"#;

#[test]
fn a_live_item_time_with_an_offset_without_colon_gives_its_start_and_end() {
    let feed = profile::stophammer().parse(HOMEGROWN_HITS_LIVE).unwrap();

    assert_eq!(feed.live_items.len(), 1);
    let item = &feed.live_items[0];
    // 2026-12-18T00:00:59Z
    assert_eq!(item.start_at, Some(1_797_552_059));
    // 2026-12-18T17:00:00Z
    assert_eq!(item.end_at, Some(1_797_613_200));
}
