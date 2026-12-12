//! The parser reads the person feed format of musicindex ADR 0144 for the
//! index rules of stophammer ADR 0130: the medium `person`, half A of a credit
//! link (`feedGuid` and `feedUrl` on `podcast:person`) and half B (`role` and
//! `group` on `podcast:remoteItem`).

use stophammer_parser::medium_group::{MediumClass, classify};
use stophammer_parser::profile;
use stophammer_parser::types::{IngestPerson, IngestRemoteFeedRef};

const NS: &str = r#"xmlns:podcast="https://podcastindex.org/namespace/1.0""#;

#[test]
fn classify_gives_person_for_the_medium_person() {
    for text in ["person", "Person", " PERSON "] {
        assert_eq!(
            classify(Some(text)),
            MediumClass::Person,
            "stophammer ADR 0130 §1: the medium {text:?} is a person feed. \
             Compare `person` with ASCII case ignored, after a trim, in `classify`."
        );
    }
}

#[test]
fn a_credit_gives_the_feed_guid_and_feed_url_of_its_entity_feed() {
    let xml = format!(
        r#"<rss {NS} version="2.0">
  <channel>
    <title>Album</title>
    <podcast:guid>album-guid</podcast:guid>
    <podcast:medium>music</podcast:medium>
    <podcast:person role="guitarist" group="music" feedGuid=" guitarist-guid " feedUrl=" https://guitarist.example/person.xml ">Ana Guitar</podcast:person>
    <podcast:person role="mastering engineer" feedGuid="  " feedUrl="">Max Master</podcast:person>
    <item>
      <guid>track-1</guid>
      <title>Track</title>
      <enclosure url="https://example.com/track-1.mp3" length="1" type="audio/mpeg"/>
      <podcast:person role="guitarist" group="music" feedGuid="guitarist-guid">Ana Guitar</podcast:person>
    </item>
  </channel>
</rss>"#
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");

    let ana = &feed.persons[0];
    assert_eq!(
        ana.feed_guid.as_deref(),
        Some("guitarist-guid"),
        "stophammer ADR 0130 §3: `extract_persons` gives the trimmed `feedGuid`"
    );
    assert_eq!(
        ana.feed_url.as_deref(),
        Some("https://guitarist.example/person.xml"),
        "stophammer ADR 0130 §3: `extract_persons` gives the trimmed `feedUrl`"
    );

    let max = &feed.persons[1];
    assert_eq!(
        (max.feed_guid.as_deref(), max.feed_url.as_deref()),
        (None, None),
        "stophammer ADR 0130 §3: an empty `feedGuid` or `feedUrl` gives None, so the \
         credit is a Name"
    );

    let track = &feed.tracks[0].persons[0];
    assert_eq!(track.feed_guid.as_deref(), Some("guitarist-guid"));
    assert_eq!(track.feed_url, None);
}

#[test]
fn a_person_feed_gives_the_role_and_group_of_each_listed_work() {
    let xml = format!(
        r#"<rss {NS} version="2.0">
  <channel>
    <title>Ana Guitar</title>
    <podcast:guid>guitarist-guid</podcast:guid>
    <podcast:medium>person</podcast:medium>
    <podcast:remoteItem medium="publisher" rel="member" feedGuid="band-guid"/>
    <podcast:remoteItem medium="music" feedGuid="album-guid" role=" guitarist " group="music"/>
    <podcast:remoteItem medium="music" feedGuid="other-guid" itemGuid="track-7" role="" group=" "/>
  </channel>
</rss>"#
    );
    let feed = profile::stophammer()
        .parse(&xml)
        .expect("person feed parses");

    assert_eq!(classify(feed.raw_medium.as_deref()), MediumClass::Person);
    let items = &feed.remote_items;
    assert_eq!(items.len(), 3);

    assert_eq!(items[0].rel.as_deref(), Some("member"));
    assert_eq!(
        (items[0].role.as_deref(), items[0].group_name.as_deref()),
        (None, None)
    );

    assert_eq!(
        (items[1].role.as_deref(), items[1].group_name.as_deref()),
        (Some("guitarist"), Some("music")),
        "stophammer ADR 0130 §3: the remote item parse gives the trimmed `role` and \
         `group` of half B"
    );

    assert_eq!(items[2].item_guid.as_deref(), Some("track-7"));
    assert_eq!(
        (items[2].role.as_deref(), items[2].group_name.as_deref()),
        (None, None),
        "stophammer ADR 0130 §3: an empty `role` or `group` gives None"
    );
}

#[test]
fn an_item_remote_item_gives_its_role_and_group() {
    let xml = format!(
        r#"<rss {NS} version="2.0">
  <channel>
    <title>Show</title>
    <podcast:guid>show-guid</podcast:guid>
    <podcast:medium>music</podcast:medium>
    <item>
      <guid>item-1</guid>
      <title>Item</title>
      <enclosure url="https://example.com/item-1.mp3" length="1" type="audio/mpeg"/>
      <podcast:remoteItem feedGuid="album-guid" role="Vocalist" group="Music"/>
    </item>
  </channel>
</rss>"#
    );
    let feed = profile::stophammer().parse(&xml).expect("feed parses");
    let remote = &feed.tracks[0].remote_items[0];
    assert_eq!(
        (remote.role.as_deref(), remote.group_name.as_deref()),
        (Some("Vocalist"), Some("Music")),
        "stophammer ADR 0130 §3: the item remote item parse keeps the raw text after \
         a trim. The node normalizes the role."
    );
}

#[test]
fn an_event_without_the_new_fields_still_reads() {
    let person: IngestPerson = serde_json::from_str(
        r#"{"position":0,"name":"Ana","role":null,"group_name":null,"href":null,"img":null,"npub":null}"#,
    )
    .expect("an old person value reads");
    assert_eq!((&person.feed_guid, &person.feed_url), (&None, &None));

    let remote: IngestRemoteFeedRef = serde_json::from_str(
        r#"{"position":0,"medium":"music","remote_feed_guid":"g","remote_feed_url":null}"#,
    )
    .expect("an old remote item value reads");
    assert_eq!((remote.role, remote.group_name), (None, None));

    let json = serde_json::to_string(&person).expect("person writes");
    assert!(
        !json.contains("feed_guid") && !json.contains("feed_url"),
        "stophammer ADR 0130 §3: a credit with no target writes no new key, so an \
         older reader sees the same value: {json}"
    );
}
