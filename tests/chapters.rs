//! The item `podcast:chapters` gives `chapters_url` and `chapters_type`.
//! The musicindex GUID pairs runner (musicindex ADR 0134 R-PAIRS-3 item 6)
//! reads the URL and does not parse XML itself (musicindex ADR 0101 R-FEED-1
//! item 4). The parser does not fetch the chapters file.

use stophammer_parser::profile;

fn feed(item_body: &str) -> String {
    format!(
        r#"<rss xmlns:podcast="https://podcastindex.org/namespace/1.0" version="2.0">
  <channel>
    <title>Chapters</title>
    <podcast:guid>feed-chapters</podcast:guid>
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
fn item_chapters_gives_url_and_type() {
    let xml = feed(
        r#"<podcast:chapters url="https://example.com/ep1.json" type="application/json+chapters"/>"#,
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(
        track.chapters_url.as_deref(),
        Some("https://example.com/ep1.json")
    );
    assert_eq!(
        track.chapters_type.as_deref(),
        Some("application/json+chapters")
    );
}

#[test]
fn no_chapters_gives_none() {
    let feed = profile::stophammer().parse(&feed("")).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(track.chapters_url, None);
    assert_eq!(track.chapters_type, None);
}

#[test]
fn blank_url_gives_none_and_keeps_the_type() {
    let xml = feed(r#"<podcast:chapters url="  " type="application/json+chapters"/>"#);
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(track.chapters_url, None);
    assert_eq!(
        track.chapters_type.as_deref(),
        Some("application/json+chapters")
    );
}

#[test]
fn url_is_trimmed_and_type_is_optional() {
    let xml = feed(r#"<podcast:chapters url=" https://example.com/ep1.json "/>"#);
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let track = &feed.tracks[0];
    assert_eq!(
        track.chapters_url.as_deref(),
        Some("https://example.com/ep1.json")
    );
    assert_eq!(track.chapters_type, None);
}

#[test]
fn chapters_in_another_namespace_is_ignored() {
    let xml = feed(
        r#"<psc:chapters xmlns:psc="http://podlove.org/simple-chapters" url="https://example.com/psc.json"/>"#,
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    assert_eq!(feed.tracks[0].chapters_url, None);
}
