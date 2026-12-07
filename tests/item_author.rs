//! The item `itunes:author` is its own value. musicindex ADR 0124
//! R-PRIVATE-4 item 3 uses only `itunes:author` for the credit line of an
//! episode. `author_name` stays as before, with the RSS `author` as its
//! fallback.

use stophammer_parser::profile;

fn feed(item_body: &str) -> String {
    format!(
        r#"<rss xmlns:podcast="https://podcastindex.org/namespace/1.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" version="2.0">
  <channel>
    <title>Authors</title>
    <podcast:guid>feed-authors</podcast:guid>
    <itunes:author>Channel Author</itunes:author>
    <item>
      <guid>item-1</guid>
      <title>Episode</title>
      <enclosure url="https://example.com/file-0.mp3" length="43200000" type="audio/mpeg"/>
      {item_body}
    </item>
  </channel>
</rss>"#
    )
}

#[test]
fn item_itunes_author_fills_both_fields() {
    let xml = feed(
        "<itunes:author>Item Author</itunes:author><author>rss@example.com (Rss Author)</author>",
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(track.itunes_author_name.as_deref(), Some("Item Author"));
    assert_eq!(track.author_name.as_deref(), Some("Item Author"));
}

#[test]
fn rss_author_does_not_fill_the_itunes_author() {
    let xml = feed("<author>rss@example.com (Rss Author)</author>");
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(track.itunes_author_name, None);
    assert_eq!(
        track.author_name.as_deref(),
        Some("rss@example.com (Rss Author)"),
        "the fallback of author_name is not changed"
    );
}

#[test]
fn channel_author_does_not_fill_the_item_itunes_author() {
    let xml = feed("");
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    assert_eq!(feed.tracks[0].itunes_author_name, None);
}

#[test]
fn overflow_duration_gives_no_duration() {
    let xml = feed("<itunes:duration>9223372036854775807:00</itunes:duration>");
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    assert_eq!(feed.tracks[0].duration_secs, None);
}
