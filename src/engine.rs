//! Feed parsing engine.
//!
//! The engine applies declarative rules to an XML DOM, extracting
//! structured feed and track data.

use std::collections::{HashMap, HashSet};

use crate::date::parse_date;
use crate::error::{ErrorKind, ParseError};
use crate::phase::Phase;
use crate::rule::{FeedField, Rule, Source, Target, TrackField};
use crate::transform::{TransformResult, apply_transform};
use crate::types::{
    FeeReading, FeedValues, IngestAlternateEnclosure, IngestAlternateSource, IngestBlockTag,
    IngestEntityId, IngestFeedData, IngestImage, IngestLink, IngestLiveItemData, IngestLiveValue,
    IngestPaymentRoute, IngestPerson, IngestPodcastNamespaceSnapshot, IngestPodcastNamespaceTag,
    IngestRemoteFeedRef, IngestSrcsetEntry, IngestTrackData, IngestTranscript, IngestValueBlock,
    IngestValueTimeSplit, RouteType, ValueTimeSplitForm,
};
use crate::web_link::web_url_or_none;

/// Podcast namespace URI used in namespace-aware feeds.
const PODCAST_NS: &str = "https://podcastindex.org/namespace/1.0";
/// Legacy Podcast Namespace URI still emitted by some feeds.
const PODCAST_NS_LEGACY: &str =
    "https://github.com/Podcastindex-org/podcast-namespace/blob/main/docs/1.0.md";
/// iTunes namespace URI used by the parser profile.
const ITUNES_NS: &str = "http://www.itunes.com/dtds/podcast-1.0.dtd";
/// HTTPS variant of the iTunes namespace URI emitted by some feeds.
const ITUNES_NS_HTTPS: &str = "https://www.itunes.com/dtds/podcast-1.0.dtd";
/// Atom namespace URI for `<atom:link rel="self">`.
const ATOM_NS: &str = "http://www.w3.org/2005/Atom";

/// The feed parsing engine.
///
/// Applies configured rules to extract structured data from RSS/Podcast XML.
///
/// # Examples
///
/// ```
/// use stophammer_parser::profile;
///
/// let xml = r#"<?xml version="1.0"?>
/// <rss xmlns:podcast="https://podcastindex.org/namespace/1.0"
///      xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
///   <channel>
///     <title>My Podcast</title>
///     <podcast:guid>abc-123</podcast:guid>
///   </channel>
/// </rss>"#;
///
/// let parser = profile::stophammer();
/// let feed = parser.parse(xml).unwrap();
/// assert_eq!(feed.title, "My Podcast");
/// assert_eq!(feed.feed_guid, "abc-123");
/// ```
pub struct FeedParser {
    pub(crate) feed_rules: Vec<Rule>,
    pub(crate) track_rules: Vec<Rule>,
    pub(crate) phases: HashSet<Phase>,
}

impl FeedParser {
    /// Creates a new builder for configuring a `FeedParser`.
    #[must_use]
    pub fn builder() -> ParserBuilder {
        ParserBuilder {
            phases: HashSet::new(),
            feed_rules: Vec::new(),
            track_rules: Vec::new(),
        }
    }

    /// Parses an RSS/Podcast XML document and applies the stophammer
    /// required-field check.
    ///
    /// This is [`FeedParser::read`] followed by
    /// [`check::required_fields`](crate::check::required_fields). That check
    /// drops each item or live item with a missing required field.
    ///
    /// # Errors
    ///
    /// Returns `ParseError` if:
    /// - The XML is malformed
    /// - No `<channel>` element is found
    /// - The feed has no `<title>`
    /// - The feed has no `podcast:guid`
    pub fn parse(&self, xml: &str) -> Result<IngestFeedData, ParseError> {
        crate::check::required_fields(self.read(xml)?)
    }

    /// Reads the values of an RSS/Podcast XML document with no
    /// required-field check (musicindex ADR 0093 R-FEED-2).
    ///
    /// A missing feed GUID, title, item GUID, item title or live status is
    /// `None`. Each item and each live item stays in the result. The app
    /// selects its own check, for example
    /// [`check::required_fields`](crate::check::required_fields).
    ///
    /// # Errors
    ///
    /// Returns `ParseError` if the XML is malformed or no `<channel>` element
    /// is found.
    pub fn read(&self, xml: &str) -> Result<FeedValues, ParseError> {
        let doc = parse_document(xml)?;
        let root = doc.root_element();

        // Find <channel> — it may be direct child of <rss> or the root itself
        let channel = find_channel(&root).ok_or(ParseError {
            kind: ErrorKind::NoChannel,
        })?;

        // Apply feed-level rules
        let mut feed = FeedDataBuilder::default();
        for rule in &self.feed_rules {
            if !self.phases.contains(&rule.phase) {
                continue;
            }
            if let Target::Feed(field) = rule.target {
                if feed.is_set(field) {
                    continue;
                }
                if let Some(value) = extract_source(&channel, &rule.source)
                    && let Some(result) = apply_transform(rule.transform, &value)
                {
                    feed.set(field, result);
                }
            }
        }

        // Extract feed-level payment routes (Phase2)
        let (feed_payment_routes, feed_value_blocks) = if self.phases.contains(&Phase::Phase2) {
            (
                extract_payment_routes(&channel),
                extract_value_blocks(&channel),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let remote_items = extract_feed_remote_items(&channel);
        let podroll = extract_feed_podroll(&channel);
        let remote_items_without_feed_guid = count_remote_items_without_feed_guid(&channel);
        let persons = if self.phases.contains(&Phase::Phase4) {
            extract_persons(&channel)
        } else {
            Vec::new()
        };
        let entity_ids = if self.phases.contains(&Phase::Phase6) {
            extract_entity_ids(&channel)
        } else {
            Vec::new()
        };
        let links = extract_links(&channel, "feed");
        let blocks = extract_blocks(&channel);
        let podcast_namespace = extract_podcast_namespace_from_node(&channel);
        let tracks = self.parse_items(&channel, &feed);
        let live_items = self.parse_live_items(&channel, &feed);

        Ok(FeedValues {
            feed_guid: feed.feed_guid,
            title: feed.title,
            description: feed.description,
            image_url: feed.image_url,
            itunes_image_url: feed.itunes_image_url,
            rss_image_url: feed.rss_image_url,
            language: feed.language,
            explicit: feed.explicit,
            itunes_type: feed.itunes_type,
            raw_medium: feed.raw_medium,
            author_name: feed.author_name,
            owner_name: feed.owner_name,
            pub_date: feed.pub_date,
            last_build_date: feed.last_build_date,
            new_feed_url: feed.new_feed_url,
            locked: feed.locked,
            locked_owner: feed.locked_owner,
            remote_items,
            podroll,
            remote_items_without_feed_guid,
            persons,
            entity_ids,
            links,
            blocks,
            podcast_namespace,
            feed_payment_routes,
            feed_value_blocks,
            live_items,
            tracks,
        })
    }

    /// Parses all `<item>` elements within the channel.
    fn parse_items(
        &self,
        channel: &roxmltree::Node,
        feed: &FeedDataBuilder,
    ) -> Vec<IngestTrackData<Option<String>>> {
        channel
            .children()
            .filter(|n| n.has_tag_name("item"))
            .map(|item| self.parse_item(&item, feed))
            .collect()
    }

    /// Parses all `<podcast:liveItem>` elements within the channel.
    fn parse_live_items(
        &self,
        channel: &roxmltree::Node,
        feed: &FeedDataBuilder,
    ) -> Vec<IngestLiveItemData<Option<String>>> {
        channel
            .children()
            .filter(|n| {
                n.is_element()
                    && n.tag_name().name() == "liveItem"
                    && is_podcast_namespace(n.tag_name().namespace())
            })
            .map(|live_item| self.parse_live_item(&live_item, feed))
            .collect()
    }

    /// Parses a single `<item>` element into track data.
    fn parse_item(
        &self,
        item: &roxmltree::Node,
        feed: &FeedDataBuilder,
    ) -> IngestTrackData<Option<String>> {
        let track = self.extract_track_fields(item, feed);

        // Extract payment routes (Phase2)
        let (payment_routes, value_blocks) = if self.phases.contains(&Phase::Phase2) {
            (extract_payment_routes(item), extract_value_blocks(item))
        } else {
            (Vec::new(), Vec::new())
        };
        let persons = if self.phases.contains(&Phase::Phase4) {
            extract_persons(item)
        } else {
            Vec::new()
        };
        let entity_ids = if self.phases.contains(&Phase::Phase6) {
            extract_entity_ids(item)
        } else {
            Vec::new()
        };
        let links = extract_links(item, "track");
        let alternate_enclosures = extract_alternate_enclosures(item);
        let transcripts = extract_transcripts(item);
        let (podcast_images, podcast_images_srcset) = if self.phases.contains(&Phase::Phase5) {
            (extract_podcast_images(item), extract_srcset_entries(item))
        } else {
            (Vec::new(), Vec::new())
        };

        // Extract value time splits (Phase3)
        let value_time_splits = if self.phases.contains(&Phase::Phase3) {
            extract_value_time_splits(item)
        } else {
            Vec::new()
        };

        // Extract item-level remote items (Phase4)
        let remote_items = if self.phases.contains(&Phase::Phase4) {
            extract_item_remote_items(item)
        } else {
            Vec::new()
        };

        IngestTrackData {
            track_guid: track.track_guid,
            title: track.title,
            pub_date: track.pub_date,
            duration_secs: track.duration_secs,
            image_url: track.image_url,
            itunes_image_url: track.itunes_image_url,
            podcast_images,
            podcast_images_srcset,
            language: track.language,
            enclosure_url: track.enclosure_url,
            enclosure_type: track.enclosure_type,
            enclosure_bytes: track.enclosure_bytes,
            alternate_enclosures,
            track_number: track.track_number,
            season: track.season,
            explicit: track.explicit,
            description: track.description,
            author_name: track.author_name,
            itunes_author_name: track.itunes_author_name,
            chapters_url: track.chapters_url,
            chapters_type: track.chapters_type,
            persons,
            entity_ids,
            links,
            payment_routes,
            value_blocks,
            value_time_splits,
            transcripts,
            remote_items,
        }
    }

    /// Parses a single `<podcast:liveItem>` element.
    fn parse_live_item(
        &self,
        live_item: &roxmltree::Node,
        feed: &FeedDataBuilder,
    ) -> IngestLiveItemData<Option<String>> {
        let track = self.extract_track_fields(live_item, feed);
        let status = normalized_optional_attribute(live_item, "status");

        let (payment_routes, value_blocks) = if self.phases.contains(&Phase::Phase2) {
            (
                extract_payment_routes(live_item),
                extract_value_blocks(live_item),
            )
        } else {
            (Vec::new(), Vec::new())
        };
        let persons = if self.phases.contains(&Phase::Phase4) {
            extract_persons(live_item)
        } else {
            Vec::new()
        };
        let entity_ids = if self.phases.contains(&Phase::Phase6) {
            extract_entity_ids(live_item)
        } else {
            Vec::new()
        };
        let links = extract_links(live_item, "live_item");
        let alternate_enclosures = extract_alternate_enclosures(live_item);
        let transcripts = extract_transcripts(live_item);

        let value_time_splits = if self.phases.contains(&Phase::Phase3) {
            extract_value_time_splits(live_item)
        } else {
            Vec::new()
        };

        // ADR 0093 §1: the first `podcast:contentLink` child element gives
        // the value. The enclosure is the stream and does not fill it.
        let content_link = links
            .iter()
            .find(|link| link.link_type == "content_link")
            .map(|link| link.url.clone());

        let live_values = extract_live_value(live_item);
        let live_value_uri = live_values.first().map(|value| value.uri.clone());
        let live_value_protocol = live_values.first().and_then(|value| value.protocol.clone());

        IngestLiveItemData {
            live_item_guid: track.track_guid,
            title: track.title,
            status,
            start_at: live_item.attribute("start").and_then(parse_date),
            end_at: live_item.attribute("end").and_then(parse_date),
            content_link,
            pub_date: track.pub_date,
            duration_secs: track.duration_secs,
            image_url: track.image_url,
            language: track.language,
            enclosure_url: track.enclosure_url,
            enclosure_type: track.enclosure_type,
            enclosure_bytes: track.enclosure_bytes,
            alternate_enclosures,
            track_number: track.track_number,
            season: track.season,
            explicit: track.explicit,
            description: track.description,
            author_name: track.author_name,
            persons,
            entity_ids,
            links,
            payment_routes,
            value_blocks,
            value_time_splits,
            transcripts,
            live_value_uri,
            live_value_protocol,
            live_values,
        }
    }

    fn extract_track_fields(
        &self,
        node: &roxmltree::Node,
        feed: &FeedDataBuilder,
    ) -> TrackDataBuilder {
        let mut track = TrackDataBuilder::default();

        for rule in &self.track_rules {
            if !self.phases.contains(&rule.phase) {
                continue;
            }
            if let Target::Track(field) = rule.target {
                if track.is_set(field) {
                    continue;
                }
                if let Some(value) = extract_source(node, &rule.source)
                    && let Some(result) = apply_transform(rule.transform, &value)
                {
                    track.set(field, result);
                }
            }
        }

        if track.language.is_none() {
            track.language.clone_from(&feed.language);
        }
        if !track.explicit_set && feed.explicit_set {
            track.explicit = feed.explicit;
            track.explicit_set = true;
        }

        track
    }
}

/// Extracts a full Podcast Namespace 1.0 snapshot from an XML document.
///
/// This preserves every Podcast Namespace element, including tags that are not
/// yet normalized into dedicated ingest fields.
///
/// # Errors
///
/// Returns [`ParseError`] when the XML cannot be parsed or no `<channel>`
/// element is present.
pub fn extract_podcast_namespace(
    xml: &str,
) -> Result<Option<IngestPodcastNamespaceSnapshot>, ParseError> {
    let doc = parse_document(xml)?;
    let root = doc.root_element();
    let channel = find_channel(&root).ok_or(ParseError {
        kind: ErrorKind::NoChannel,
    })?;
    Ok(extract_podcast_namespace_from_node(&channel))
}

/// Builder for configuring a [`FeedParser`].
pub struct ParserBuilder {
    pub(crate) phases: HashSet<Phase>,
    pub(crate) feed_rules: Vec<Rule>,
    pub(crate) track_rules: Vec<Rule>,
}

impl ParserBuilder {
    /// Enables all defined phases.
    #[must_use]
    pub fn all_phases(mut self) -> Self {
        for &p in Phase::all() {
            self.phases.insert(p);
        }
        self
    }

    /// Enables a single phase.
    #[must_use]
    pub fn phase(mut self, p: Phase) -> Self {
        self.phases.insert(p);
        self
    }

    /// Enables multiple phases.
    #[must_use]
    pub fn phases(mut self, ps: &[Phase]) -> Self {
        for &p in ps {
            self.phases.insert(p);
        }
        self
    }

    /// Adds a single extraction rule, routed to feed or track rules
    /// based on its target.
    #[must_use]
    pub fn rule(mut self, rule: Rule) -> Self {
        match rule.target {
            Target::Feed(_) => self.feed_rules.push(rule),
            Target::Track(_) => self.track_rules.push(rule),
        }
        self
    }

    /// Builds the configured `FeedParser`.
    #[must_use]
    pub fn build(self) -> FeedParser {
        FeedParser {
            feed_rules: self.feed_rules,
            track_rules: self.track_rules,
            phases: self.phases,
        }
    }
}

// --- Extraction helpers ---

/// Finds the `<channel>` element in the document.
/// Parses `xml` after the depth check of [`crate::depth`]. Each parse of
/// this crate uses this function, because a parse of a very deep document
/// stops the process.
fn parse_document(xml: &str) -> Result<roxmltree::Document<'_>, ParseError> {
    if crate::depth::is_too_deep(xml) {
        return Err(ParseError {
            kind: ErrorKind::TooDeep,
        });
    }
    Ok(roxmltree::Document::parse(xml)?)
}

fn find_channel<'a>(root: &'a roxmltree::Node<'a, 'a>) -> Option<roxmltree::Node<'a, 'a>> {
    // Could be <rss><channel> or just <channel> at root
    if root.has_tag_name("channel") {
        return Some(*root);
    }
    root.children().find(|n| n.has_tag_name("channel"))
}

/// Extracts a text value from a node according to a [`Source`] specification.
fn extract_source(node: &roxmltree::Node, source: &Source) -> Option<String> {
    match source {
        Source::ChildText { tag, ns } => find_child(node, tag, *ns).and_then(|n| child_text(&n)),
        Source::ChildTextFallback { tags } => {
            for &(tag, ref ns) in *tags {
                if let Some(text) = find_child(node, tag, *ns).and_then(|n| child_text(&n)) {
                    return Some(text);
                }
            }
            None
        }
        Source::ChildAttr { tag, ns, attr } => {
            find_child(node, tag, *ns).and_then(|n| n.attribute(*attr).map(String::from))
        }
        Source::NestedText {
            parent,
            parent_ns,
            child,
            child_ns,
        } => {
            // `parent_ns: None` matches each namespace, so `image` also
            // matches `itunes:image`. Use the first parent with the child.
            node.children()
                .filter(|n| {
                    n.is_element()
                        && n.tag_name().name() == *parent
                        && namespace_matches(n.tag_name().namespace(), *parent_ns)
                })
                .find_map(|parent_node| {
                    find_child(&parent_node, child, *child_ns).and_then(|n| child_text(&n))
                })
        }
        Source::Attr { tag, ns, attr } => {
            find_child(node, tag, *ns).and_then(|n| n.attribute(*attr).map(String::from))
        }
    }
}

/// Finds the first child element matching a local name and optional namespace.
fn find_child<'a>(
    node: &'a roxmltree::Node<'a, '_>,
    tag: &str,
    ns: Option<&str>,
) -> Option<roxmltree::Node<'a, 'a>> {
    node.children().find(|n| {
        n.is_element()
            && n.tag_name().name() == tag
            && namespace_matches(n.tag_name().namespace(), ns)
    })
}

fn namespace_matches(actual: Option<&str>, expected: Option<&str>) -> bool {
    match expected {
        Some(PODCAST_NS) => is_podcast_namespace(actual),
        Some(ITUNES_NS) => is_itunes_namespace(actual),
        Some(uri) => actual == Some(uri),
        None => true,
    }
}

fn is_podcast_namespace(actual: Option<&str>) -> bool {
    matches!(actual, Some(PODCAST_NS | PODCAST_NS_LEGACY))
}

fn is_itunes_namespace(actual: Option<&str>) -> bool {
    actual.is_some_and(|uri| {
        let normalized = uri.trim().to_ascii_lowercase();
        normalized == ITUNES_NS || normalized == ITUNES_NS_HTTPS
    })
}

/// Extracts text content from an element, handling both direct text and nested text nodes.
fn child_text(node: &roxmltree::Node) -> Option<String> {
    // Collect all text children (handles mixed content, CDATA, etc.)
    let text: String = node
        .children()
        .filter(roxmltree::Node::is_text)
        .filter_map(|n| n.text())
        .collect();

    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_owned())
    }
}

/// Reads each direct live value in feed sequence (ADR 0125 section 1)
fn extract_live_value(node: &roxmltree::Node) -> Vec<IngestLiveValue> {
    node.children()
        .filter(|child| {
            child.is_element()
                && child.tag_name().name() == "liveValue"
                && is_podcast_namespace(child.tag_name().namespace())
        })
        .filter_map(|child| {
            let uri = child.attribute("uri")?.trim();
            if uri.is_empty() {
                return None;
            }
            let protocol = child
                .attribute("protocol")
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            Some(IngestLiveValue {
                uri: uri.to_owned(),
                protocol,
            })
        })
        .collect()
}

/// Reads one `podcast:valueRecipient` element into a payment route.
///
/// A track payment route and a local-form value time split recipient
/// (stophammer ADR 0073 §1) use this same rule. A recipient with no address,
/// or an empty address, gives no route.
fn read_payment_recipient(
    recipient: &roxmltree::Node,
    value_type: &str,
    value_method: Option<&str>,
    block_index: u32,
) -> Option<IngestPaymentRoute> {
    let address = match recipient.attribute("address") {
        Some(a) if !a.trim().is_empty() => a.trim().to_owned(),
        _ => return None, // Skip recipients without an address
    };

    // musicindex ADR 0093 R-FEED-4: each of `type`, `split` and `fee` keeps
    // its text adjacent to its parsed form. A default is in the parsed form only.
    let type_text = recipient.attribute("type").map(String::from);
    let route_type_str = type_text
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase);
    let route_type = match route_type_str.as_deref() {
        None | Some("node") => RouteType::Node,
        Some("lnaddress") => RouteType::Lnaddress,
        Some(value) => RouteType::Other(value.to_owned()),
    };

    let split_text = recipient.attribute("split").map(String::from);
    let split = split_text
        .as_deref()
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(0);

    let fee_text = recipient.attribute("fee").map(String::from);
    let fee = FeeReading::from_text(fee_text.as_deref()).is_fee();

    Some(IngestPaymentRoute {
        value_type: value_type.to_owned(),
        value_method: value_method.map(str::to_owned),
        block_index,
        recipient_name: recipient.attribute("name").map(String::from),
        route_type,
        type_text,
        address,
        custom_key: recipient.attribute("customKey").map(String::from),
        custom_value: recipient.attribute("customValue").map(String::from),
        split,
        split_text,
        fee,
        fee_text,
    })
}

/// Gives each direct `podcast:value` child of a node with its block fields,
/// in source order.
fn value_block_nodes<'a, 'input>(
    node: &roxmltree::Node<'a, 'input>,
) -> impl Iterator<Item = (IngestValueBlock, roxmltree::Node<'a, 'input>)> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "value"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .enumerate()
        .map(|(block_position, value_node)| {
            let block = IngestValueBlock {
                value_type: normalized_attribute(&value_node, "type", "lightning"),
                value_method: normalized_optional_attribute(&value_node, "method"),
                block_index: u32::try_from(block_position).unwrap_or(u32::MAX),
            };
            (block, value_node)
        })
}

/// Extracts each `podcast:value` block of a node, with or without recipients.
fn extract_value_blocks(node: &roxmltree::Node) -> Vec<IngestValueBlock> {
    value_block_nodes(node).map(|(block, _)| block).collect()
}

/// Extracts `podcast:value > podcast:valueRecipient` payment routes from a node.
fn extract_payment_routes(node: &roxmltree::Node) -> Vec<IngestPaymentRoute> {
    let mut routes = Vec::new();

    for (block, value_node) in value_block_nodes(node) {
        let IngestValueBlock {
            value_type,
            value_method,
            block_index,
        } = block;
        for recipient in value_node.children().filter(|n| {
            n.is_element()
                && n.tag_name().name() == "valueRecipient"
                && is_podcast_namespace(n.tag_name().namespace())
        }) {
            if let Some(route) = read_payment_recipient(
                &recipient,
                &value_type,
                value_method.as_deref(),
                block_index,
            ) {
                routes.push(route);
            }
        }
    }

    routes
}

/// Extracts channel-level `podcast:block` tags in source order.
///
/// ADR 0057 §5 owns this extraction. Each tag has an optional `id` attribute
/// and text content. Both are trimmed. An empty `id` gives `None`.
fn extract_blocks(channel: &roxmltree::Node) -> Vec<IngestBlockTag> {
    let mut blocks = Vec::new();

    for block_node in channel.children().filter(|n| {
        n.is_element()
            && n.tag_name().name() == "block"
            && is_podcast_namespace(n.tag_name().namespace())
    }) {
        let id = block_node.attribute("id").and_then(|id| {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed.to_owned())
            }
        });

        let value = child_text(&block_node).unwrap_or_default();

        blocks.push(IngestBlockTag { id, value });
    }

    blocks
}

/// Parses an attribute as a finite number. A missing or unreadable attribute
/// gives `None`.
fn parse_finite_f64_attribute(node: &roxmltree::Node, name: &str) -> Option<f64> {
    node.attribute(name)
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite())
}

fn normalized_attribute(node: &roxmltree::Node, name: &str, default: &str) -> String {
    node.attribute(name)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map_or_else(|| default.to_owned(), str::to_ascii_lowercase)
}

fn normalized_optional_attribute(node: &roxmltree::Node, name: &str) -> Option<String> {
    node.attribute(name)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
}

/// Extracts each `podcast:valueTimeSplit` that the specification permits, in
/// the remote form and the local form (stophammer ADR 0073 §1).
///
/// The parser ignores the non-spec `split` attribute on the element. The
/// rules apply in this order:
///
/// 1. `startTime` must parse as a finite number of 0 or more. Else drop.
/// 2. Count the `podcast:remoteItem` and `podcast:valueRecipient` children.
///    Children of both kinds, two or more `remoteItem`, or no child: drop.
/// 3. Remote form: `feedGuid` must be non-empty after trim. Else drop.
///    `itemGuid` is optional.
/// 4. Local form: read each recipient with the rule of a track payment
///    route. If no recipient stays, drop.
/// 5. `remotePercentage`: absent gives `None`. A value that does not parse
///    as a finite number drops the split. The stated number is kept with no
///    limit.
/// 6. `duration` and `remoteStartTime`: a value that does not parse as a
///    finite number gives `None`.
#[expect(
    clippy::too_many_lines,
    reason = "This extraction keeps ordered value-block metadata with each split."
)]
fn extract_value_time_splits(node: &roxmltree::Node) -> Vec<IngestValueTimeSplit> {
    let mut splits = Vec::new();

    for (block, value_node) in value_block_nodes(node) {
        let IngestValueBlock {
            value_type,
            value_method,
            block_index,
        } = block;
        for vts in value_node.children().filter(|n| {
            n.is_element()
                && n.tag_name().name() == "valueTimeSplit"
                && is_podcast_namespace(n.tag_name().namespace())
        }) {
            // Rule 1: startTime must be a finite number of 0 or more.
            let Some(start_time_secs) =
                parse_finite_f64_attribute(&vts, "startTime").filter(|v| *v >= 0.0)
            else {
                continue;
            };

            let remote_items: Vec<_> = vts
                .children()
                .filter(|n| {
                    n.is_element()
                        && n.tag_name().name() == "remoteItem"
                        && is_podcast_namespace(n.tag_name().namespace())
                })
                .collect();
            let recipient_nodes: Vec<_> = vts
                .children()
                .filter(|n| {
                    n.is_element()
                        && n.tag_name().name() == "valueRecipient"
                        && is_podcast_namespace(n.tag_name().namespace())
                })
                .collect();

            // Rule 2: one kind of child, and at most one remoteItem.
            let has_remote_item = remote_items.len() == 1;
            let has_recipients = !recipient_nodes.is_empty();
            if remote_items.len() > 1 || (has_remote_item && has_recipients) {
                continue;
            }

            let (
                form,
                remote_feed_guid,
                remote_item_guid,
                remote_feed_url,
                remote_start_time_secs,
                recipients,
            ) = if has_remote_item {
                // Rule 3: the remote form needs a non-empty feedGuid.
                let remote = &remote_items[0];
                let Some(remote_feed_guid) = remote
                    .attribute("feedGuid")
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                    .map(str::to_owned)
                else {
                    continue;
                };

                let remote_item_guid = remote
                    .attribute("itemGuid")
                    .map(str::trim)
                    .filter(|g| !g.is_empty())
                    .map(str::to_owned);

                let remote_feed_url = remote.attribute("feedUrl").map(str::to_owned);

                // Rule 6: remoteStartTime gives None when it does not parse.
                let remote_start_time_secs = parse_finite_f64_attribute(&vts, "remoteStartTime");

                (
                    ValueTimeSplitForm::Remote,
                    Some(remote_feed_guid),
                    remote_item_guid,
                    remote_feed_url,
                    remote_start_time_secs,
                    Vec::new(),
                )
            } else if has_recipients {
                // Rule 4: the local form needs at least one kept recipient.
                let recipients: Vec<IngestPaymentRoute> = recipient_nodes
                    .iter()
                    .filter_map(|recipient| {
                        read_payment_recipient(
                            recipient,
                            &value_type,
                            value_method.as_deref(),
                            block_index,
                        )
                    })
                    .collect();
                if recipients.is_empty() {
                    continue;
                }

                (
                    ValueTimeSplitForm::Local,
                    None,
                    None,
                    None,
                    None,
                    recipients,
                )
            } else {
                // Rule 2: no child of either kind.
                continue;
            };

            // Rule 5: remotePercentage drops the split when stated but
            // unreadable. The stated number is kept with no limit.
            let remote_percentage = match vts.attribute("remotePercentage") {
                None => None,
                Some(raw) => match raw.parse::<f64>().ok().filter(|v| v.is_finite()) {
                    Some(value) => Some(value),
                    None => continue,
                },
            };

            // Rule 6: duration gives None when it does not parse.
            let duration_secs = parse_finite_f64_attribute(&vts, "duration");

            splits.push(IngestValueTimeSplit {
                value_type: value_type.clone(),
                value_method: value_method.clone(),
                block_index,
                form,
                start_time_secs,
                duration_secs,
                remote_feed_guid,
                remote_item_guid,
                remote_feed_url,
                remote_start_time_secs,
                remote_percentage,
                recipients,
            });
        }
    }

    splits
}

fn extract_feed_remote_items(channel: &roxmltree::Node) -> Vec<IngestRemoteFeedRef> {
    let mut refs = Vec::new();
    let mut position: usize = 0;

    // First, check if there is a podcast:publisher wrapper.
    let has_podcast_publisher = channel.children().any(|child| {
        child.is_element()
            && child.tag_name().name() == "publisher"
            && is_podcast_namespace(child.tag_name().namespace())
    });

    // Track whether we have seen a bare publisher item.
    let mut seen_bare_publisher = false;

    for child in channel.children() {
        if !child.is_element() || !is_podcast_namespace(child.tag_name().namespace()) {
            continue;
        }
        match child.tag_name().name() {
            "remoteItem" => {
                let is_publisher_reference = if has_podcast_publisher {
                    false
                } else {
                    // If no podcast:publisher, first bare publisher item is the publisher.
                    let medium = child.attribute("medium").map(str::to_owned);
                    if medium.as_deref() == Some("publisher") && !seen_bare_publisher {
                        seen_bare_publisher = true;
                        true
                    } else {
                        false
                    }
                };
                append_remote_ref(
                    &mut refs,
                    &mut position,
                    &child,
                    None,
                    is_publisher_reference,
                );
            }
            // Podcast Namespace also allows the channel-level publisher
            // relationship to be expressed as <podcast:publisher> wrapping
            // a <podcast:remoteItem>. A nested remoteItem with no explicit
            // medium is implicitly medium="publisher".
            "publisher" => {
                for nested in child.children().filter(|n| {
                    n.is_element()
                        && n.tag_name().name() == "remoteItem"
                        && is_podcast_namespace(n.tag_name().namespace())
                }) {
                    append_remote_ref(&mut refs, &mut position, &nested, Some("publisher"), true);
                }
            }
            _ => {}
        }
    }

    refs
}

/// Counts the `podcast:remoteItem` elements below the channel that have no
/// `feedGuid`, or an empty one after trim. Each read of a remote item drops
/// such an element, so this count is what a caller has as the warning.
fn count_remote_items_without_feed_guid(channel: &roxmltree::Node) -> u32 {
    let count = channel
        .descendants()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "remoteItem"
                && is_podcast_namespace(n.tag_name().namespace())
                && n.attribute("feedGuid")
                    .is_none_or(|guid| guid.trim().is_empty())
        })
        .count();
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Reads the `podcast:remoteItem` children of each channel
/// `podcast:podroll` (stophammer ADR 0107 §1). The podroll has its own
/// positions, and an entry is never a publisher reference.
fn extract_feed_podroll(channel: &roxmltree::Node) -> Vec<IngestRemoteFeedRef> {
    let mut refs = Vec::new();
    let mut position: usize = 0;
    for podroll in channel.children().filter(|child| {
        child.is_element()
            && child.tag_name().name() == "podroll"
            && is_podcast_namespace(child.tag_name().namespace())
    }) {
        for remote in podroll.children().filter(|n| {
            n.is_element()
                && n.tag_name().name() == "remoteItem"
                && is_podcast_namespace(n.tag_name().namespace())
        }) {
            append_remote_ref(&mut refs, &mut position, &remote, None, false);
        }
    }
    refs
}

fn append_remote_ref(
    refs: &mut Vec<IngestRemoteFeedRef>,
    position: &mut usize,
    remote: &roxmltree::Node<'_, '_>,
    default_medium: Option<&str>,
    publisher_reference: bool,
) {
    let Some(remote_feed_guid) = remote
        .attribute("feedGuid")
        .map(str::trim)
        .filter(|v| !v.is_empty())
    else {
        return;
    };
    let medium = remote
        .attribute("medium")
        .map(str::to_owned)
        .or_else(|| default_medium.map(str::to_owned));
    let item_guid = remote
        .attribute("itemGuid")
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    let item_title = remote
        .attribute("title")
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_owned);
    refs.push(IngestRemoteFeedRef {
        position: usize_to_i64(*position),
        medium,
        remote_feed_guid: remote_feed_guid.to_owned(),
        remote_feed_url: remote.attribute("feedUrl").map(str::to_owned),
        rel: remote
            .attribute("rel")
            .filter(|v| !v.is_empty())
            .map(str::to_owned),
        item_guid,
        item_title,
        role: trimmed_attribute(remote, "role"),
        group_name: trimmed_attribute(remote, "group"),
        publisher_reference,
    });
    *position += 1;
}

fn extract_item_remote_items(item: &roxmltree::Node) -> Vec<IngestRemoteFeedRef> {
    let mut refs = Vec::new();

    for (position, remote) in item
        .children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "remoteItem"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .enumerate()
    {
        // Skip remoteItems that are inside valueTimeSplit
        if remote
            .ancestors()
            .skip(1)
            .any(|a| a.has_tag_name("valueTimeSplit"))
        {
            continue;
        }

        let Some(remote_feed_guid) = remote
            .attribute("feedGuid")
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            continue;
        };

        let item_guid = remote
            .attribute("itemGuid")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);
        let item_title = remote
            .attribute("title")
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_owned);

        refs.push(IngestRemoteFeedRef {
            position: usize_to_i64(position),
            medium: remote.attribute("medium").map(str::to_owned),
            remote_feed_guid: remote_feed_guid.to_owned(),
            remote_feed_url: remote.attribute("feedUrl").map(str::to_owned),
            rel: remote
                .attribute("rel")
                .filter(|v| !v.is_empty())
                .map(str::to_owned),
            item_guid,
            item_title,
            role: trimmed_attribute(&remote, "role"),
            group_name: trimmed_attribute(&remote, "group"),
            publisher_reference: false,
        });
    }

    refs
}

fn extract_persons(node: &roxmltree::Node) -> Vec<IngestPerson> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "person"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .enumerate()
        .filter_map(|(position, child)| {
            let name = child_text(&child)?;
            Some(IngestPerson {
                position: usize_to_i64(position),
                name,
                role: child.attribute("role").map(str::to_owned),
                group_name: child.attribute("group").map(str::to_owned),
                href: child.attribute("href").map(str::to_owned),
                img: child.attribute("img").map(str::to_owned),
                npub: child.attribute("npub").map(str::to_owned),
                feed_guid: trimmed_attribute(&child, "feedGuid"),
                feed_url: trimmed_attribute(&child, "feedUrl"),
            })
        })
        .collect()
}

/// The value of an attribute after a trim. A missing or empty value gives
/// `None`.
fn trimmed_attribute(node: &roxmltree::Node<'_, '_>, name: &str) -> Option<String> {
    node.attribute(name)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn extract_entity_ids(node: &roxmltree::Node) -> Vec<IngestEntityId> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "txt"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .enumerate()
        .filter_map(|(position, child)| {
            let purpose = child.attribute("purpose")?.trim().to_ascii_lowercase();
            let scheme = match purpose.as_str() {
                "npub" => "nostr_npub",
                _ => return None,
            };
            let value = child_text(&child)?;
            Some(IngestEntityId {
                position: usize_to_i64(position),
                scheme: scheme.to_owned(),
                value,
            })
        })
        .collect()
}

fn extract_links(node: &roxmltree::Node, entity_type: &str) -> Vec<IngestLink> {
    let mut links = Vec::new();

    for child in node.children().filter(roxmltree::Node::is_element) {
        let link_meta = match (
            child.tag_name().namespace(),
            child.tag_name().name(),
            entity_type,
        ) {
            (None, "link", "feed") => Some(("website", "feed.link")),
            (None, "link", "track" | "live_item") => Some(("web_page", "entity.link")),
            (Some(ATOM_NS), "link", "feed")
                if child
                    .attribute("rel")
                    .is_some_and(|rel| rel.eq_ignore_ascii_case("self")) =>
            {
                Some(("self_feed", "feed.atom:link[@rel='self']"))
            }
            (Some(ATOM_NS), "link", "feed")
                if child
                    .attribute("rel")
                    .is_some_and(|rel| rel.eq_ignore_ascii_case("alternate")) =>
            {
                Some(("website", "feed.atom:link[@rel='alternate']"))
            }
            (Some(ATOM_NS), "link", "track")
                if child
                    .attribute("rel")
                    .is_some_and(|rel| rel.eq_ignore_ascii_case("alternate")) =>
            {
                Some(("web_page", "entity.atom:link[@rel='alternate']"))
            }
            (Some(ATOM_NS), "link", "live_item")
                if child
                    .attribute("rel")
                    .is_some_and(|rel| rel.eq_ignore_ascii_case("alternate")) =>
            {
                Some(("web_page", "entity.atom:link[@rel='alternate']"))
            }
            (ns, "funding", "feed") if is_podcast_namespace(ns) => {
                Some(("funding", "feed.podcast:funding"))
            }
            (ns, "funding", _) if is_podcast_namespace(ns) => {
                Some(("funding", "entity.podcast:funding"))
            }
            (ns, "contentLink", "live_item") if is_podcast_namespace(ns) => {
                Some(("content_link", "live_item.podcast:contentLink"))
            }
            _ => None,
        };

        let Some((link_type, extraction_path)) = link_meta else {
            continue;
        };

        let url = if link_type == "funding" {
            child
                .attribute("url")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        } else if child.tag_name().namespace() == Some(ATOM_NS) || link_type == "content_link" {
            child
                .attribute("href")
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        } else {
            child_text(&child)
                .map(|text| text.trim().to_owned())
                .filter(|s| !s.is_empty())
        };

        let Some(url) = url else { continue };

        // ADR 0082 §1 and ADR 0093 §2: a funding tag and a content link
        // have a label.
        let label = if matches!(link_type, "funding" | "content_link") {
            child_text(&child)
        } else {
            None
        };

        links.push(IngestLink {
            position: usize_to_i64(links.len()),
            link_type: link_type.to_owned(),
            url,
            label,
            extraction_path: extraction_path.to_owned(),
        });
    }

    links
}

/// Extracts each `podcast:image` child of a node, in the sequence of the feed.
///
/// The parser skips an element with an empty or a missing `href`.
fn extract_podcast_images(node: &roxmltree::Node) -> Vec<IngestImage> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "image"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .filter_map(|n| {
            let href = n
                .attribute("href")
                .map(str::trim)
                .filter(|v| !v.is_empty())?;
            Some(IngestImage {
                href: href.to_owned(),
                purpose: normalized_optional_attribute(&n, "purpose"),
            })
        })
        .collect()
}

/// Extracts each `srcset` candidate of each `podcast:images` child of a node,
/// in the sequence of the feed.
fn extract_srcset_entries(node: &roxmltree::Node) -> Vec<IngestSrcsetEntry> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "images"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .filter_map(|n| n.attribute("srcset"))
        .flat_map(|srcset| srcset.split(','))
        .filter_map(|candidate| {
            let mut parts = candidate.split_whitespace();
            let url = parts.next()?.to_owned();
            let descriptor = parts.collect::<Vec<_>>().join(" ");
            let descriptor = (!descriptor.is_empty()).then_some(descriptor);
            let width = descriptor
                .as_deref()
                .and_then(|d| d.strip_suffix('w'))
                .and_then(|w| w.parse::<i64>().ok())
                .filter(|w| *w > 0);
            Some(IngestSrcsetEntry {
                url,
                descriptor,
                width,
            })
        })
        .collect()
}

fn extract_alternate_sources(node: &roxmltree::Node) -> Vec<IngestAlternateSource> {
    node.children()
        .filter(|n| {
            n.is_element()
                && n.tag_name().name() == "source"
                && is_podcast_namespace(n.tag_name().namespace())
        })
        .filter_map(|n| {
            let uri = n.attribute("uri")?.trim();
            if uri.is_empty() {
                return None;
            }
            Some(IngestAlternateSource {
                uri: uri.to_owned(),
                content_type: n
                    .attribute("contentType")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned),
            })
        })
        .collect()
}

/// Extracts each `podcast:alternateEnclosure` of an item or a live item.
///
/// Each source keeps its trimmed URI and content type in feed sequence (ADR 0132 §1).
/// The enclosure keeps its default flag, bitrate, height, language and codecs.
/// `url` is the first web source, else the `url` attribute.
/// The parser skips an element when no source or attribute gives a URL.
fn extract_alternate_enclosures(node: &roxmltree::Node) -> Vec<IngestAlternateEnclosure> {
    let mut enclosures = Vec::new();

    for child in node.children().filter(roxmltree::Node::is_element) {
        if child.tag_name().name() != "alternateEnclosure"
            || !is_podcast_namespace(child.tag_name().namespace())
        {
            continue;
        }

        let sources = extract_alternate_sources(&child);
        let Some(url) = sources
            .iter()
            .find_map(|source| web_url_or_none(Some(&source.uri)))
            .or_else(|| {
                child
                    .attribute("url")
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_owned)
            })
        else {
            continue;
        };

        let mime_type = child
            .attribute("type")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let bytes = child
            .attribute("length")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .and_then(|value| value.parse::<i64>().ok());
        let rel = child
            .attribute("rel")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let title = child
            .attribute("title")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);

        let is_default = child
            .attribute("default")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        let bitrate = child
            .attribute("bitrate")
            .and_then(|value| value.trim().parse::<f64>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0)
            .map(f64::round)
            // The exclusive limit is 2^63 because `f64` cannot hold `i64::MAX`.
            .filter(|value| *value < 9_223_372_036_854_775_808.0)
            .map(|value| {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "the value is rounded and in range"
                )]
                let value = value as i64;
                value
            });
        let height = child
            .attribute("height")
            .and_then(|value| value.trim().parse::<i64>().ok())
            .filter(|value| *value >= 0);
        let lang = child
            .attribute("lang")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let codecs = child
            .attribute("codecs")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);

        enclosures.push(IngestAlternateEnclosure {
            position: usize_to_i64(enclosures.len()),
            url,
            sources,
            is_default,
            bitrate,
            height,
            lang,
            codecs,
            mime_type,
            bytes,
            rel,
            title,
            extraction_path: "entity.podcast:alternateEnclosure".to_owned(),
        });
    }

    enclosures
}

fn extract_transcripts(node: &roxmltree::Node) -> Vec<IngestTranscript> {
    let mut transcripts = Vec::new();

    for child in node.children().filter(roxmltree::Node::is_element) {
        if child.tag_name().name() != "transcript"
            || !is_podcast_namespace(child.tag_name().namespace())
        {
            continue;
        }

        let Some(url) = child
            .attribute("url")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned)
        else {
            continue;
        };

        let mime_type = child
            .attribute("type")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let language = child
            .attribute("language")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let rel = child
            .attribute("rel")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);

        transcripts.push(IngestTranscript {
            position: usize_to_i64(transcripts.len()),
            url,
            mime_type,
            language,
            rel,
        });
    }

    transcripts
}

fn extract_podcast_namespace_from_node(
    channel: &roxmltree::Node,
) -> Option<IngestPodcastNamespaceSnapshot> {
    let tags = channel
        .descendants()
        .filter(|node| node.is_element() && is_podcast_namespace(node.tag_name().namespace()))
        .enumerate()
        .map(|(position, node)| IngestPodcastNamespaceTag {
            position: usize_to_i64(position),
            entity_scope: podcast_entity_scope(&node).to_owned(),
            entity_guid: podcast_entity_guid(&node),
            path: podcast_node_path(&node),
            tag: format!("podcast:{}", node.tag_name().name()),
            attributes: podcast_attributes(&node),
            text: normalized_node_text(&node),
        })
        .collect::<Vec<_>>();

    (!tags.is_empty()).then_some(IngestPodcastNamespaceSnapshot { tags })
}

fn podcast_entity_scope(node: &roxmltree::Node) -> &'static str {
    if node
        .ancestors()
        .skip(1)
        .any(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "item")
    {
        "item"
    } else if node.ancestors().skip(1).any(|ancestor| {
        ancestor.is_element()
            && ancestor.tag_name().name() == "liveItem"
            && is_podcast_namespace(ancestor.tag_name().namespace())
    }) {
        "live_item"
    } else {
        "channel"
    }
}

fn podcast_entity_guid(node: &roxmltree::Node) -> Option<String> {
    let live_item_ancestor = node.ancestors().skip(1).find(|ancestor| {
        ancestor.is_element()
            && ancestor.tag_name().name() == "liveItem"
            && is_podcast_namespace(ancestor.tag_name().namespace())
    });
    if let Some(live_item) = live_item_ancestor {
        return find_child(&live_item, "guid", None).and_then(|guid| child_text(&guid));
    }

    let item_ancestor = node
        .ancestors()
        .skip(1)
        .find(|ancestor| ancestor.is_element() && ancestor.tag_name().name() == "item")?;

    find_child(&item_ancestor, "guid", None).and_then(|guid| child_text(&guid))
}

fn podcast_node_path(node: &roxmltree::Node) -> String {
    node.ancestors()
        .filter(roxmltree::Node::is_element)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .map(|ancestor| {
            if is_podcast_namespace(ancestor.tag_name().namespace()) {
                format!("podcast:{}", ancestor.tag_name().name())
            } else {
                ancestor.tag_name().name().to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn podcast_attributes(node: &roxmltree::Node) -> HashMap<String, String> {
    node.attributes()
        .map(|attribute| (attribute.name().to_owned(), attribute.value().to_owned()))
        .collect()
}

fn normalized_node_text(node: &roxmltree::Node) -> Option<String> {
    let text: String = node
        .children()
        .filter(roxmltree::Node::is_text)
        .filter_map(|child| child.text())
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn usize_to_i64(value: usize) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

// --- Feed/Track data builders ---

#[derive(Default)]
struct FeedDataBuilder {
    feed_guid: Option<String>,
    title: Option<String>,
    description: Option<String>,
    image_url: Option<String>,
    itunes_image_url: Option<String>,
    rss_image_url: Option<String>,
    language: Option<String>,
    explicit: bool,
    explicit_set: bool,
    itunes_type: Option<String>,
    raw_medium: Option<String>,
    author_name: Option<String>,
    owner_name: Option<String>,
    pub_date: Option<i64>,
    last_build_date: Option<i64>,
    new_feed_url: Option<String>,
    locked: Option<bool>,
    locked_owner: Option<String>,
}

impl FeedDataBuilder {
    fn is_set(&self, field: FeedField) -> bool {
        match field {
            FeedField::FeedGuid => self.feed_guid.is_some(),
            FeedField::Title => self.title.is_some(),
            FeedField::Description => self.description.is_some(),
            FeedField::ImageUrl => self.image_url.is_some(),
            FeedField::Language => self.language.is_some(),
            FeedField::Explicit => self.explicit_set,
            FeedField::ItunesType => self.itunes_type.is_some(),
            FeedField::RawMedium => self.raw_medium.is_some(),
            FeedField::AuthorName => self.author_name.is_some(),
            FeedField::OwnerName => self.owner_name.is_some(),
            FeedField::PubDate => self.pub_date.is_some(),
            FeedField::LastBuildDate => self.last_build_date.is_some(),
            FeedField::NewFeedUrl => self.new_feed_url.is_some(),
            FeedField::Locked => self.locked.is_some(),
            FeedField::LockedOwner => self.locked_owner.is_some(),
            FeedField::ItunesImageUrl => self.itunes_image_url.is_some(),
            FeedField::RssImageUrl => self.rss_image_url.is_some(),
        }
    }

    fn set(&mut self, field: FeedField, value: TransformResult) {
        match (field, value) {
            (FeedField::FeedGuid, TransformResult::Text(v)) => self.feed_guid = Some(v),
            (FeedField::Title, TransformResult::Text(v)) => self.title = Some(v),
            (FeedField::Description, TransformResult::Text(v)) => self.description = Some(v),
            (FeedField::ImageUrl, TransformResult::Text(v)) => self.image_url = Some(v),
            (FeedField::Language, TransformResult::Text(v)) => self.language = Some(v),
            (FeedField::Explicit, TransformResult::Bool(v)) => {
                self.explicit = v;
                self.explicit_set = true;
            }
            (FeedField::ItunesType, TransformResult::Text(v)) => self.itunes_type = Some(v),
            (FeedField::RawMedium, TransformResult::Text(v)) => self.raw_medium = Some(v),
            (FeedField::AuthorName, TransformResult::Text(v)) => self.author_name = Some(v),
            (FeedField::OwnerName, TransformResult::Text(v)) => self.owner_name = Some(v),
            (FeedField::PubDate, TransformResult::Int(v)) => self.pub_date = Some(v),
            (FeedField::LastBuildDate, TransformResult::Int(v)) => {
                self.last_build_date = Some(v);
            }
            (FeedField::NewFeedUrl, TransformResult::Text(v)) => self.new_feed_url = Some(v),
            (FeedField::Locked, TransformResult::Bool(v)) => self.locked = Some(v),
            (FeedField::LockedOwner, TransformResult::Text(v)) => self.locked_owner = Some(v),
            (FeedField::ItunesImageUrl, TransformResult::Text(v)) => {
                self.itunes_image_url = Some(v);
            }
            (FeedField::RssImageUrl, TransformResult::Text(v)) => self.rss_image_url = Some(v),
            _ => {} // Type mismatch — silently skip
        }
    }
}

#[derive(Default)]
struct TrackDataBuilder {
    track_guid: Option<String>,
    title: Option<String>,
    pub_date: Option<i64>,
    duration_secs: Option<i64>,
    image_url: Option<String>,
    itunes_image_url: Option<String>,
    language: Option<String>,
    enclosure_url: Option<String>,
    enclosure_type: Option<String>,
    enclosure_bytes: Option<i64>,
    track_number: Option<i64>,
    season: Option<i64>,
    explicit: bool,
    explicit_set: bool,
    description: Option<String>,
    author_name: Option<String>,
    itunes_author_name: Option<String>,
    chapters_url: Option<String>,
    chapters_type: Option<String>,
}

impl TrackDataBuilder {
    fn is_set(&self, field: TrackField) -> bool {
        match field {
            TrackField::TrackGuid => self.track_guid.is_some(),
            TrackField::Title => self.title.is_some(),
            TrackField::PubDate => self.pub_date.is_some(),
            TrackField::DurationSecs => self.duration_secs.is_some(),
            TrackField::ImageUrl => self.image_url.is_some(),
            TrackField::ItunesImageUrl => self.itunes_image_url.is_some(),
            TrackField::Language => self.language.is_some(),
            TrackField::EnclosureUrl => self.enclosure_url.is_some(),
            TrackField::EnclosureType => self.enclosure_type.is_some(),
            TrackField::EnclosureBytes => self.enclosure_bytes.is_some(),
            TrackField::TrackNumber => self.track_number.is_some(),
            TrackField::Season => self.season.is_some(),
            TrackField::Explicit => self.explicit_set,
            TrackField::Description => self.description.is_some(),
            TrackField::AuthorName => self.author_name.is_some(),
            TrackField::ItunesAuthorName => self.itunes_author_name.is_some(),
            TrackField::ChaptersUrl => self.chapters_url.is_some(),
            TrackField::ChaptersType => self.chapters_type.is_some(),
        }
    }

    fn set(&mut self, field: TrackField, value: TransformResult) {
        match (field, value) {
            (TrackField::TrackGuid, TransformResult::Text(v)) => self.track_guid = Some(v),
            (TrackField::Title, TransformResult::Text(v)) => self.title = Some(v),
            (TrackField::PubDate, TransformResult::Int(v)) => self.pub_date = Some(v),
            (TrackField::DurationSecs, TransformResult::Int(v)) => self.duration_secs = Some(v),
            (TrackField::ImageUrl, TransformResult::Text(v)) => self.image_url = Some(v),
            (TrackField::ItunesImageUrl, TransformResult::Text(v)) => {
                self.itunes_image_url = Some(v);
            }
            (TrackField::Language, TransformResult::Text(v)) => self.language = Some(v),
            (TrackField::EnclosureUrl, TransformResult::Text(v)) => self.enclosure_url = Some(v),
            (TrackField::EnclosureType, TransformResult::Text(v)) => self.enclosure_type = Some(v),
            (TrackField::EnclosureBytes, TransformResult::Int(v)) => self.enclosure_bytes = Some(v),
            (TrackField::TrackNumber, TransformResult::Int(v)) => self.track_number = Some(v),
            (TrackField::Season, TransformResult::Int(v)) => self.season = Some(v),
            (TrackField::Explicit, TransformResult::Bool(v)) => {
                self.explicit = v;
                self.explicit_set = true;
            }
            (TrackField::Description, TransformResult::Text(v)) => self.description = Some(v),
            (TrackField::AuthorName, TransformResult::Text(v)) => self.author_name = Some(v),
            (TrackField::ItunesAuthorName, TransformResult::Text(v)) => {
                self.itunes_author_name = Some(v);
            }
            (TrackField::ChaptersUrl, TransformResult::Text(v)) => self.chapters_url = Some(v),
            (TrackField::ChaptersType, TransformResult::Text(v)) => self.chapters_type = Some(v),
            _ => {} // Type mismatch — silently skip
        }
    }
}
