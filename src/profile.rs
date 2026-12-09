//! Preconfigured parser profiles.
//!
//! These provide ready-to-use [`FeedParser`](crate::engine::FeedParser) instances
//! with standard rule sets for common use cases.

use crate::engine::FeedParser;
use crate::phase::Phase;
use crate::rule::{FeedField, Rule, Source, Target, TrackField};
use crate::transform::Transform;

/// Podcast namespace URI.
const PODCAST_NS: &str = "https://podcastindex.org/namespace/1.0";

/// iTunes namespace URI.
const ITUNES_NS: &str = "http://www.itunes.com/dtds/podcast-1.0.dtd";

/// Full stophammer parser with all phases enabled.
///
/// Extracts all supported fields from RSS 2.0, iTunes, and podcast
/// namespace elements.
///
/// # Examples
///
/// ```
/// let parser = stophammer_parser::profile::stophammer();
/// // parser is ready to parse any podcast RSS feed
/// ```
#[must_use]
pub fn stophammer() -> FeedParser {
    FeedParser::builder()
        .all_phases()
        .feed_rule(feed_rules())
        .track_rule(track_rules())
        .build()
}

/// Minimal parser — RSS 2.0 core and Phase 1 only.
///
/// Useful for testing or lightweight extraction where iTunes and payment
/// data are not needed.
#[must_use]
pub fn minimal() -> FeedParser {
    FeedParser::builder()
        .phase(Phase::Rss2Core)
        .phase(Phase::Phase1)
        .feed_rule(feed_rules())
        .track_rule(track_rules())
        .build()
}

/// Full stophammer parser with a custom phase set.
#[must_use]
pub fn stophammer_phases_only(phases: &[Phase]) -> FeedParser {
    FeedParser::builder()
        .phases(phases)
        .feed_rule(feed_rules())
        .track_rule(track_rules())
        .build()
}

// Extend ParserBuilder with batch rule insertion
impl crate::engine::ParserBuilder {
    /// Adds all rules from a batch function returning feed rules.
    #[must_use]
    pub fn feed_rule(mut self, rules: Vec<Rule>) -> Self {
        self.feed_rules.extend(rules);
        self
    }

    /// Adds all rules from a batch function returning track rules.
    #[must_use]
    pub fn track_rule(mut self, rules: Vec<Rule>) -> Self {
        self.track_rules.extend(rules);
        self
    }
}

/// Returns all feed-level extraction rules.
#[expect(
    clippy::too_many_lines,
    reason = "the feed rule table is intentionally declared inline for auditability"
)]
fn feed_rules() -> Vec<Rule> {
    vec![
        // Phase1: podcast:guid
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildText {
                tag: "guid",
                ns: Some(PODCAST_NS),
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::FeedGuid),
        },
        // Phase1: podcast:medium
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildText {
                tag: "medium",
                ns: Some(PODCAST_NS),
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::RawMedium),
        },
        // RSS2: title
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "title",
                ns: None,
            },
            transform: Transform::DecodeEntities,
            target: Target::Feed(FeedField::Title),
        },
        // RSS2: description (with HTML stripping)
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "description",
                ns: None,
            },
            transform: Transform::StripHtml,
            target: Target::Feed(FeedField::Description),
        },
        // iTunes: summary as description fallback
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "summary",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::StripHtml,
            target: Target::Feed(FeedField::Description),
        },
        // RSS2: language
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "language",
                ns: None,
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::Language),
        },
        // RSS2: pubDate
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "pubDate",
                ns: None,
            },
            transform: Transform::ParseDate,
            target: Target::Feed(FeedField::PubDate),
        },
        // RSS2: lastBuildDate is the feed build time, not a publication date.
        // It has its own field so a claim can name the element it came from.
        // stophammer ADR 0043 owns this rule.
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "lastBuildDate",
                ns: None,
            },
            transform: Transform::ParseDate,
            target: Target::Feed(FeedField::LastBuildDate),
        },
        // iTunes: image (href attribute)
        Rule {
            phase: Phase::Itunes,
            source: Source::Attr {
                tag: "image",
                ns: Some(ITUNES_NS),
                attr: "href",
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::ImageUrl),
        },
        // Podcast Namespace: images srcset fallback
        Rule {
            phase: Phase::Phase5,
            source: Source::Attr {
                tag: "images",
                ns: Some(PODCAST_NS),
                attr: "srcset",
            },
            transform: Transform::FirstSrcsetUrl,
            target: Target::Feed(FeedField::ImageUrl),
        },
        // RSS2: image > url fallback
        Rule {
            phase: Phase::Rss2Core,
            source: Source::NestedText {
                parent: "image",
                parent_ns: None,
                child: "url",
                child_ns: None,
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::ImageUrl),
        },
        // Each image source as its own value (musicindex ADR 0096 R-IMAGE-1)
        Rule {
            phase: Phase::Itunes,
            source: Source::Attr {
                tag: "image",
                ns: Some(ITUNES_NS),
                attr: "href",
            },
            transform: Transform::TrimText,
            target: Target::Feed(FeedField::ItunesImageUrl),
        },
        Rule {
            phase: Phase::Rss2Core,
            source: Source::NestedText {
                parent: "image",
                parent_ns: None,
                child: "url",
                child_ns: None,
            },
            transform: Transform::TrimText,
            target: Target::Feed(FeedField::RssImageUrl),
        },
        // iTunes: explicit
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "explicit",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::ExplicitBool,
            target: Target::Feed(FeedField::Explicit),
        },
        // iTunes: type
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "type",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::None,
            target: Target::Feed(FeedField::ItunesType),
        },
        // iTunes: author
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "author",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::DecodeEntities,
            target: Target::Feed(FeedField::AuthorName),
        },
        // iTunes: owner > name (Sprint 5 fix: nested extraction)
        Rule {
            phase: Phase::Itunes,
            source: Source::NestedText {
                parent: "owner",
                parent_ns: Some(ITUNES_NS),
                child: "name",
                child_ns: Some(ITUNES_NS),
            },
            transform: Transform::DecodeEntities,
            target: Target::Feed(FeedField::OwnerName),
        },
        // iTunes: new-feed-url. Stophammer ADR 0052 owns this rule.
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "new-feed-url",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::TrimText,
            target: Target::Feed(FeedField::NewFeedUrl),
        },
        // Podcast: locked flag. Stophammer ADR 0052 owns this rule.
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildText {
                tag: "locked",
                ns: Some(PODCAST_NS),
            },
            transform: Transform::LockedBool,
            target: Target::Feed(FeedField::Locked),
        },
        // Podcast: locked owner attribute. Stophammer ADR 0052 owns this rule.
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildAttr {
                tag: "locked",
                ns: Some(PODCAST_NS),
                attr: "owner",
            },
            transform: Transform::TrimText,
            target: Target::Feed(FeedField::LockedOwner),
        },
    ]
}

/// Returns all track-level extraction rules.
#[expect(
    clippy::too_many_lines,
    reason = "the track rule table is intentionally declared inline for auditability"
)]
fn track_rules() -> Vec<Rule> {
    vec![
        // RSS2: guid
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "guid",
                ns: None,
            },
            transform: Transform::None,
            target: Target::Track(TrackField::TrackGuid),
        },
        // RSS2: title
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "title",
                ns: None,
            },
            transform: Transform::DecodeEntities,
            target: Target::Track(TrackField::Title),
        },
        // RSS2: pubDate
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "pubDate",
                ns: None,
            },
            transform: Transform::ParseDate,
            target: Target::Track(TrackField::PubDate),
        },
        // RSS2: enclosure attributes
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildAttr {
                tag: "enclosure",
                ns: None,
                attr: "url",
            },
            transform: Transform::None,
            target: Target::Track(TrackField::EnclosureUrl),
        },
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildAttr {
                tag: "enclosure",
                ns: None,
                attr: "type",
            },
            transform: Transform::None,
            target: Target::Track(TrackField::EnclosureType),
        },
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildAttr {
                tag: "enclosure",
                ns: None,
                attr: "length",
            },
            transform: Transform::ParseInt,
            target: Target::Track(TrackField::EnclosureBytes),
        },
        // iTunes: duration
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "duration",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::ParseDuration,
            target: Target::Track(TrackField::DurationSecs),
        },
        // iTunes: episode number
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "episode",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::ParseInt,
            target: Target::Track(TrackField::TrackNumber),
        },
        // Podcast: episode number (fallback)
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildText {
                tag: "episode",
                ns: Some(PODCAST_NS),
            },
            transform: Transform::ParseInt,
            target: Target::Track(TrackField::TrackNumber),
        },
        // iTunes: season
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "season",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::ParseInt,
            target: Target::Track(TrackField::Season),
        },
        // Podcast: season (fallback)
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildText {
                tag: "season",
                ns: Some(PODCAST_NS),
            },
            transform: Transform::ParseInt,
            target: Target::Track(TrackField::Season),
        },
        // Podcast: chapters file reference. The parser does not fetch it.
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildAttr {
                tag: "chapters",
                ns: Some(PODCAST_NS),
                attr: "url",
            },
            transform: Transform::TrimText,
            target: Target::Track(TrackField::ChaptersUrl),
        },
        Rule {
            phase: Phase::Phase1,
            source: Source::ChildAttr {
                tag: "chapters",
                ns: Some(PODCAST_NS),
                attr: "type",
            },
            transform: Transform::TrimText,
            target: Target::Track(TrackField::ChaptersType),
        },
        // iTunes: explicit (Sprint 5 fix: accepts both "yes" and "true")
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "explicit",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::ExplicitBool,
            target: Target::Track(TrackField::Explicit),
        },
        // RSS2: description (with HTML stripping)
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "description",
                ns: None,
            },
            transform: Transform::StripHtml,
            target: Target::Track(TrackField::Description),
        },
        // RSS2: item-level language
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "language",
                ns: None,
            },
            transform: Transform::None,
            target: Target::Track(TrackField::Language),
        },
        // iTunes: summary as description fallback
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "summary",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::StripHtml,
            target: Target::Track(TrackField::Description),
        },
        // iTunes: item-level artwork (overrides feed artwork for this track)
        Rule {
            phase: Phase::Itunes,
            source: Source::Attr {
                tag: "image",
                ns: Some(ITUNES_NS),
                attr: "href",
            },
            transform: Transform::None,
            target: Target::Track(TrackField::ImageUrl),
        },
        // Podcast Namespace: item-level images srcset fallback
        Rule {
            phase: Phase::Phase5,
            source: Source::Attr {
                tag: "images",
                ns: Some(PODCAST_NS),
                attr: "srcset",
            },
            transform: Transform::FirstSrcsetUrl,
            target: Target::Track(TrackField::ImageUrl),
        },
        // iTunes: item-level artwork as its own value (musicindex ADR 0096
        // R-IMAGE-1). The channel image does not fill it.
        Rule {
            phase: Phase::Itunes,
            source: Source::Attr {
                tag: "image",
                ns: Some(ITUNES_NS),
                attr: "href",
            },
            transform: Transform::TrimText,
            target: Target::Track(TrackField::ItunesImageUrl),
        },
        // iTunes: author
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "author",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::DecodeEntities,
            target: Target::Track(TrackField::AuthorName),
        },
        // iTunes: author as its own value. The RSS author does not fill it.
        Rule {
            phase: Phase::Itunes,
            source: Source::ChildText {
                tag: "author",
                ns: Some(ITUNES_NS),
            },
            transform: Transform::DecodeEntities,
            target: Target::Track(TrackField::ItunesAuthorName),
        },
        // RSS2: author fallback
        Rule {
            phase: Phase::Rss2Core,
            source: Source::ChildText {
                tag: "author",
                ns: None,
            },
            transform: Transform::DecodeEntities,
            target: Target::Track(TrackField::AuthorName),
        },
    ]
}
