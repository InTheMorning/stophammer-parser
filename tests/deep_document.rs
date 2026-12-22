//! A feed with very deep elements must give an error, not stop the process.

use stophammer_parser::{FeedParser, extract_podcast_namespace};

fn deep_feed(levels: usize) -> String {
    let mut xml = String::from("<rss><channel><title>t</title>");
    xml.push_str(&"<a>".repeat(levels));
    xml.push_str(&"</a>".repeat(levels));
    xml.push_str("</channel></rss>");
    xml
}

#[test]
fn a_feed_with_200_000_levels_gives_an_error() {
    let xml = deep_feed(200_000);
    let parser = FeedParser::builder().all_phases().build();
    assert!(parser.read(&xml).is_err());
    assert!(parser.parse(&xml).is_err());
    assert!(extract_podcast_namespace(&xml).is_err());
}
