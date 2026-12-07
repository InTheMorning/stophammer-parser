//! Tests for `podcast:liveValue` on a `podcast:liveItem` (ADR 0064 §3).

use stophammer_parser::profile;

/// Legacy Podcast Namespace URI, still emitted by some feeds.
const PODCAST_NS_LEGACY: &str =
    "https://github.com/Podcastindex-org/podcast-namespace/blob/main/docs/1.0.md";

#[test]
fn live_value_with_uri_and_protocol_is_read() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
          <podcast:liveValue uri="https://relay.example/event?event_id=a" protocol="socket.io"/>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(feed.live_items.len(), 1);
    assert_eq!(
        feed.live_items[0].live_values,
        vec![stophammer_parser::types::IngestLiveValue {
            uri: "https://relay.example/event?event_id=a".into(),
            protocol: Some("socket.io".into())
        }]
    );
    assert_eq!(
        feed.live_items[0].live_value_uri.as_deref(),
        Some("https://relay.example/event?event_id=a")
    );
    assert_eq!(
        feed.live_items[0].live_value_protocol.as_deref(),
        Some("socket.io")
    );
}

#[test]
fn live_item_without_live_value_gives_none_for_both_fields() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(feed.live_items.len(), 1);
    assert_eq!(feed.live_items[0].live_value_uri, None);
    assert_eq!(feed.live_items[0].live_value_protocol, None);
    assert!(feed.live_items[0].live_values.is_empty());
}

#[test]
fn identifier_only_uri_stays_as_is() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
          <podcast:liveValue uri="event-one" protocol="socket.io"/>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(
        feed.live_items[0].live_value_uri.as_deref(),
        Some("event-one")
    );
}

#[test]
fn empty_uri_gives_none_for_both_fields() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
          <podcast:liveValue uri="" protocol="socket.io"/>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(feed.live_items[0].live_value_uri, None);
    assert_eq!(feed.live_items[0].live_value_protocol, None);
    assert!(feed.live_items[0].live_values.is_empty());
}

#[test]
fn whitespace_around_attributes_is_trimmed() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
          <podcast:liveValue uri="  https://relay.example/trimmed  " protocol="  socket.io  "/>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(
        feed.live_items[0].live_value_uri.as_deref(),
        Some("https://relay.example/trimmed")
    );
    assert_eq!(
        feed.live_items[0].live_value_protocol.as_deref(),
        Some("socket.io")
    );
}

#[test]
fn legacy_namespace_live_value_is_read() {
    let xml = format!(
        r#"<?xml version="1.0"?>
    <rss xmlns:pi="{PODCAST_NS_LEGACY}">
      <channel>
        <title>Test</title>
        <pi:guid>feed-guid</pi:guid>
        <pi:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
          <pi:liveValue uri="https://relay.example/legacy" protocol="socket.io"/>
        </pi:liveItem>
      </channel>
    </rss>"#
    );

    let feed = profile::stophammer().parse(&xml).unwrap();

    assert_eq!(
        feed.live_items[0].live_value_uri.as_deref(),
        Some("https://relay.example/legacy")
    );
}

#[test]
fn channel_and_item_level_live_value_does_not_fill_a_live_item() {
    let xml = r#"<?xml version="1.0"?>
    <rss xmlns:podcast="https://podcastindex.org/namespace/1.0">
      <channel>
        <title>Test</title>
        <podcast:guid>feed-guid</podcast:guid>
        <podcast:liveValue uri="https://relay.example/channel-leak" protocol="socket.io"/>
        <item>
          <guid>track-1</guid>
          <title>Track One</title>
          <podcast:liveValue uri="https://relay.example/item-leak" protocol="socket.io"/>
        </item>
        <podcast:liveItem status="live">
          <guid>live-1</guid>
          <title>Live One</title>
        </podcast:liveItem>
      </channel>
    </rss>"#;

    let feed = profile::stophammer().parse(xml).unwrap();

    assert_eq!(feed.tracks.len(), 1);
    assert_eq!(feed.live_items.len(), 1);
    assert_eq!(feed.live_items[0].live_value_uri, None);
    assert_eq!(feed.live_items[0].live_value_protocol, None);
    assert!(feed.live_items[0].live_values.is_empty());
}

fn values(tags: &str) -> stophammer_parser::types::IngestLiveItemData {
    let xml = format!(
        r#"<rss xmlns:podcast="https://podcastindex.org/namespace/1.0"><channel>
        <title>Test</title><podcast:guid>feed-guid</podcast:guid>
        <podcast:liveItem status="live"><guid>live-1</guid><title>Live</title>{tags}</podcast:liveItem>
        </channel></rss>"#
    );
    profile::stophammer()
        .parse(&xml)
        .unwrap()
        .live_items
        .remove(0)
}

#[test]
fn two_live_values_are_read_in_feed_order() {
    let item = values(
        r#"<podcast:liveValue uri=" first " protocol=" socket.io "/>
        <podcast:liveValue uri="second" protocol="musicindex"/>"#,
    );
    assert_eq!(item.live_values.len(), 2);
    assert_eq!(item.live_values[0].uri, "first");
    assert_eq!(item.live_values[1].uri, "second");
    assert_eq!(item.live_values[1].protocol.as_deref(), Some("musicindex"));
    assert_eq!(item.live_value_uri.as_deref(), Some("first"));
    assert_eq!(item.live_value_protocol.as_deref(), Some("socket.io"));
}

#[test]
fn a_live_value_with_an_empty_uri_gives_no_entry() {
    let item = values(
        r#"<podcast:liveValue uri=""/><podcast:liveValue/>
        <podcast:liveValue uri="second" protocol=" "/>
        <wrapper><podcast:liveValue uri="nested"/></wrapper>"#,
    );
    assert_eq!(item.live_values.len(), 1);
    assert_eq!(item.live_value_uri.as_deref(), Some("second"));
    assert_eq!(item.live_values[0].protocol, None);
}

#[test]
fn two_live_values_with_one_protocol_give_two_entries() {
    let item = values(
        r#"<podcast:liveValue uri="first" protocol="Socket.IO"/>
        <podcast:liveValue uri="first" protocol="Socket.IO"/>"#,
    );
    assert_eq!(item.live_values.len(), 2);
    assert_eq!(item.live_values[0], item.live_values[1]);
    assert_eq!(item.live_values[0].protocol.as_deref(), Some("Socket.IO"));
}
