//! `podcast:alternateEnclosure` gives its URIs in `podcast:source` child
//! elements. The parser keeps each source, and `url` is the first source
//! with the scheme `http` or `https`.

use stophammer_parser::profile;
use stophammer_parser::types::IngestAlternateSource;

fn source(uri: &str, content_type: Option<&str>) -> IngestAlternateSource {
    IngestAlternateSource {
        uri: uri.to_owned(),
        content_type: content_type.map(str::to_owned),
    }
}

fn item_feed(item_body: &str) -> String {
    format!(
        r#"<rss xmlns:podcast="https://podcastindex.org/namespace/1.0" version="2.0">
  <channel>
    <title>Alternates</title>
    <podcast:guid>feed-alternates</podcast:guid>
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

/// The form of the real feed `themnshow.xml` (partytime fixture, line 93):
/// two alternates, each with one `podcast:source` and one
/// `podcast:integrity`, and no `url` attribute.
#[test]
fn source_children_give_the_alternate_url() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure type="audio/mpeg" length="56113920" bitrate="128000" lang="EN" default="true" title="Standard">
        <podcast:source uri="https://op3.dev/e,pg=7a2d292c-8656-5fcf-88d2-31b10e54d7c7/mikeneumann.show/assets/static/themnshow054-20240914-FINAL.mp3"/>
        <podcast:integrity type="sri" value="sha384-8uYM8wvgwX5fUJOX3TMwSMIuVxtgxEzfO39iMjBe/l+R7sr1KRn+h8zMpilupYDR"/>
      </podcast:alternateEnclosure>
      <podcast:alternateEnclosure type="audio/mpeg" length="28089720" bitrate="64000" lang="EN" default="false" title="mono">
        <podcast:source uri="https://op3.dev/e,pg=7a2d292c-8656-5fcf-88d2-31b10e54d7c7/mikeneumann.show/assets/static/themnshow054-20240914-FINAL-mono64.mp3"/>
        <podcast:integrity type="sri" value="sha384-7M2z1g2eMpc8v8TRyk24JXcJTQdKpWkp5+9+L2NUkNzcGHIWeKnMCaEfIhqep+Ka"/>
      </podcast:alternateEnclosure>"#,
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let alternates = &feed.tracks[0].alternate_enclosures;
    assert_eq!(alternates.len(), 2, "each alternate with a source is kept");

    let standard = "https://op3.dev/e,pg=7a2d292c-8656-5fcf-88d2-31b10e54d7c7/mikeneumann.show/assets/static/themnshow054-20240914-FINAL.mp3";
    let mono = "https://op3.dev/e,pg=7a2d292c-8656-5fcf-88d2-31b10e54d7c7/mikeneumann.show/assets/static/themnshow054-20240914-FINAL-mono64.mp3";

    assert!(alternates[0].is_default);
    assert_eq!(alternates[0].bitrate, Some(128_000));
    assert_eq!(alternates[0].lang.as_deref(), Some("EN"));
    assert_eq!(alternates[0].position, 0);
    assert_eq!(alternates[0].url, standard);
    assert_eq!(alternates[0].sources, vec![source(standard, None)]);
    assert_eq!(alternates[0].mime_type.as_deref(), Some("audio/mpeg"));
    assert_eq!(alternates[0].bytes, Some(56_113_920));
    assert_eq!(alternates[0].title.as_deref(), Some("Standard"));

    assert!(!alternates[1].is_default);
    assert_eq!(alternates[1].bitrate, Some(64_000));
    assert_eq!(alternates[1].lang.as_deref(), Some("EN"));
    assert_eq!(alternates[1].position, 1);
    assert_eq!(alternates[1].url, mono);
    assert_eq!(alternates[1].sources, vec![source(mono, None)]);
    assert_eq!(alternates[1].mime_type.as_deref(), Some("audio/mpeg"));
    assert_eq!(alternates[1].bytes, Some(28_089_720));
    assert_eq!(alternates[1].title.as_deref(), Some("mono"));
}

/// An `ipfs://` first source stays in `sources`. `url` is the first `https`
/// source. An empty `uri` is not a source, and a source `uri` is trimmed.
#[test]
fn url_is_the_first_web_source() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure type="audio/mpeg" length="43200000">
        <podcast:source uri="ipfs://someRandomMpegFile"/>
        <podcast:source uri="  "/>
        <podcast:source uri=" https://example.com/file-0.mp3 "/>
        <podcast:source uri="https://mirror.example.com/file-0.mp3"/>
      </podcast:alternateEnclosure>"#,
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let alternates = &feed.tracks[0].alternate_enclosures;
    assert_eq!(alternates.len(), 1);
    assert_eq!(alternates[0].url, "https://example.com/file-0.mp3");
    assert_eq!(
        alternates[0].sources,
        vec![
            source("ipfs://someRandomMpegFile", None),
            source("https://example.com/file-0.mp3", None),
            source("https://mirror.example.com/file-0.mp3", None),
        ]
    );
}

/// An element with only a `url` attribute keeps the earlier behavior. An
/// element with only a non-web source uses the `url` attribute. An element
/// with no web source and no `url` attribute is skipped, and the position
/// counts only the kept elements.
#[test]
fn url_attribute_is_the_fallback() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure url="https://cdn.example.com/song.flac" type="audio/flac" length="222" title="Lossless"/>
      <podcast:alternateEnclosure type="audio/mpeg">
        <podcast:source uri="ipfs://onlyIpfs"/>
      </podcast:alternateEnclosure>
      <podcast:alternateEnclosure url="https://cdn.example.com/song.opus" type="audio/ogg">
        <podcast:source uri="ipfs://opusOnIpfs"/>
      </podcast:alternateEnclosure>"#,
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let alternates = &feed.tracks[0].alternate_enclosures;
    assert_eq!(alternates.len(), 2, "the element with no URL is skipped");

    assert_eq!(alternates[0].position, 0);
    assert_eq!(alternates[0].url, "https://cdn.example.com/song.flac");
    assert!(alternates[0].sources.is_empty());
    assert_eq!(alternates[0].mime_type.as_deref(), Some("audio/flac"));

    assert_eq!(alternates[1].position, 1);
    assert_eq!(alternates[1].url, "https://cdn.example.com/song.opus");
    assert_eq!(
        alternates[1].sources,
        vec![source("ipfs://opusOnIpfs", None)]
    );
}

#[test]
fn alternate_attributes_and_source_content_types_are_kept() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure bitrate=" 96000.6 " height=" 720 " codecs=" opus " lang=" EN " default=" TRUE ">
          <podcast:source uri=" ipfs://audio " contentType=" audio/ogg "/>
          <podcast:source uri=" https://example.com/audio.opus "/>
        </podcast:alternateEnclosure>"#,
    );
    let feed = profile::stophammer().parse(&xml).unwrap();
    let alternate = &feed.tracks[0].alternate_enclosures[0];
    assert_eq!(alternate.bitrate, Some(96_001));
    assert_eq!(alternate.height, Some(720));
    assert_eq!(alternate.codecs.as_deref(), Some("opus"));
    assert_eq!(alternate.lang.as_deref(), Some("EN"));
    assert!(alternate.is_default);
    assert_eq!(alternate.url, "https://example.com/audio.opus");
    assert_eq!(
        alternate.sources,
        vec![
            source("ipfs://audio", Some("audio/ogg")),
            source("https://example.com/audio.opus", None),
        ]
    );
}

#[test]
fn invalid_alternate_attributes_give_empty_values() {
    for attributes in [
        r#"bitrate="fast" height="1.5""#,
        r#"bitrate="-5" height="-1""#,
        r#"bitrate="NaN" height="9223372036854775808""#,
        r#"bitrate="inf" height="fast""#,
        r#"bitrate="-inf" height="""#,
        r#"bitrate="9223372036854775808""#,
        r#"bitrate="1e100""#,
        r#"bitrate="""#,
    ] {
        let xml = item_feed(&format!(
            r#"<podcast:alternateEnclosure url="https://example.com/audio" {attributes} lang="" codecs="  " default="yes">
              <podcast:source uri="https://example.com/audio" contentType="  "/>
            </podcast:alternateEnclosure>"#,
        ));
        let feed = profile::stophammer().parse(&xml).unwrap();
        let alternate = &feed.tracks[0].alternate_enclosures[0];
        assert_eq!(alternate.bitrate, None, "{attributes}");
        assert_eq!(alternate.height, None, "{attributes}");
        assert_eq!(alternate.lang, None);
        assert_eq!(alternate.codecs, None);
        assert!(!alternate.is_default);
        assert_eq!(alternate.sources[0].content_type, None);
    }
}

#[test]
fn zero_and_large_valid_numeric_attributes_are_kept() {
    for (bitrate, expected) in [("0", 0), ("9223372036854774784", 9_223_372_036_854_774_784)] {
        let xml = item_feed(&format!(
            r#"<podcast:alternateEnclosure url="https://example.com/audio" bitrate="{bitrate}" height="0"/>"#,
        ));
        let feed = profile::stophammer().parse(&xml).unwrap();
        let alternate = &feed.tracks[0].alternate_enclosures[0];
        assert_eq!(alternate.bitrate, Some(expected));
        assert_eq!(alternate.height, Some(0));
    }
}

#[test]
fn live_items_keep_the_same_alternate_fields() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure bitrate="96000.6" height="720" codecs="opus" lang="EN" default="TRUE">
          <podcast:source uri="ipfs://audio" contentType="audio/ogg"/>
          <podcast:source uri="https://example.com/audio.opus"/>
        </podcast:alternateEnclosure>"#,
    );
    let track_feed = profile::stophammer().parse(&xml).unwrap();
    let live_xml = xml
        .replace("<item>", r#"<podcast:liveItem status="live">"#)
        .replace("</item>", "</podcast:liveItem>");
    let live_feed = profile::stophammer().parse(&live_xml).unwrap();
    assert_eq!(live_feed.live_items.len(), 1);
    assert_eq!(
        live_feed.live_items[0].alternate_enclosures,
        track_feed.tracks[0].alternate_enclosures
    );
}

#[cfg(feature = "serde")]
#[test]
fn json_without_new_fields_uses_empty_values() {
    use stophammer_parser::types::IngestAlternateEnclosure;

    let alternate: IngestAlternateEnclosure =
        serde_json::from_str(r#"{"position":0,"url":"https://example.com/audio"}"#).unwrap();
    assert!(!alternate.is_default);
    assert_eq!(alternate.bitrate, None);
    assert_eq!(alternate.height, None);
    assert_eq!(alternate.lang, None);
    assert_eq!(alternate.codecs, None);
    assert!(alternate.sources.is_empty());

    let source: IngestAlternateSource =
        serde_json::from_str(r#"{"uri":"https://example.com/audio"}"#).unwrap();
    assert_eq!(source.content_type, None);
}

#[cfg(feature = "serde")]
#[test]
fn json_round_trip_keeps_alternate_fields_and_sources() {
    let xml = item_feed(
        r#"<podcast:alternateEnclosure bitrate="96000.6" height="720" codecs="opus" lang="EN" default="TRUE">
          <podcast:source uri="ipfs://audio" contentType="audio/ogg"/>
          <podcast:source uri="https://example.com/audio.opus"/>
        </podcast:alternateEnclosure>"#,
    );
    let feed = profile::stophammer().parse(&xml).unwrap();
    let alternate = &feed.tracks[0].alternate_enclosures[0];
    let json = serde_json::to_value(alternate).unwrap();
    assert_eq!(json["sources"][0]["uri"], "ipfs://audio");
    assert_eq!(json["sources"][0]["content_type"], "audio/ogg");
    assert_eq!(json["sources"][1]["content_type"], serde_json::Value::Null);
    let decoded = serde_json::from_value(json).unwrap();
    assert_eq!(*alternate, decoded);
}
