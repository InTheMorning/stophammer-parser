//! The parser drops a `podcast:remoteItem` with no `feedGuid`. The count
//! `remote_items_without_feed_guid` tells a caller that it did (publisher
//! audit of 2026-12-22).

use stophammer_parser::{check, profile};

fn feed(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:podcast="https://podcastindex.org/namespace/1.0">
  <channel>
    <title>Label</title>
    <podcast:guid>feed-count</podcast:guid>
    <podcast:medium>publisher</podcast:medium>
    {body}
  </channel>
</rss>"#
    )
}

#[test]
fn a_remote_item_with_no_feed_guid_is_counted() {
    let xml = feed(
        r#"<podcast:remoteItem medium="music" feedGuid="album-1" feedUrl="https://example.com/1.xml"/>
    <podcast:remoteItem medium="music" feedGuid="" feedUrl="https://example.com/2.xml"/>
    <podcast:remoteItem medium="music" feedGuid="  " feedUrl="https://example.com/3.xml"/>
    <podcast:remoteItem medium="music" feedUrl="https://example.com/4.xml"/>
    <podcast:podroll><podcast:remoteItem feedUrl="https://example.com/5.xml"/></podcast:podroll>
    <item>
      <title>Song</title>
      <guid>song-1</guid>
      <podcast:remoteItem feedUrl="https://example.com/6.xml"/>
    </item>"#,
    );
    let values = profile::stophammer().read(&xml).expect("read");
    assert_eq!(
        values.remote_items.len(),
        1,
        "one remote item has a feedGuid"
    );
    assert_eq!(values.remote_items_without_feed_guid, 5);
    let data = check::required_fields(values).expect("required fields");
    assert_eq!(data.remote_items_without_feed_guid, 5);
}

#[test]
fn a_feed_with_a_feed_guid_on_each_remote_item_has_no_warning() {
    let xml = feed(r#"<podcast:remoteItem medium="music" feedGuid="album-1"/>"#);
    let values = profile::stophammer().read(&xml).expect("read");
    assert_eq!(values.remote_items_without_feed_guid, 0);
}
