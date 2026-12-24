//! Finds the first video YouTube lists for a search, so asking a pet to play something opens the video itself.
//!
//! Reads the public results page, the same one the browser would open. Ads, channels, playlists and Shorts use other
//! item types and are skipped. Any failure returns `None` and the caller opens the results page instead.

use serde_json::Value;
use std::time::Duration;

const RESULTS: &str = "https://www.youtube.com/results?search_query=";
/// The user is waiting for the browser to open, so give up early and show the results page.
const TIMEOUT: Duration = Duration::from_secs(5);
/// The page keeps its data in this script assignment.
const DATA_START: &str = "var ytInitialData = ";
const DATA_END: &str = ";</script>";

/// Address of the results page for `query`, which must already be URL encoded.
pub fn results_url(query: &str) -> String {
    format!("{RESULTS}{query}")
}

/// Watch page of the first video on the results page `url`. `None` when `url` is not a results page or nothing usable
/// came back. Blocks the calling thread.
pub fn first_result(url: &str) -> Option<String> {
    if !url.starts_with(RESULTS) {
        return None;
    }
    let fetch = async {
        reqwest::Client::builder()
            .timeout(TIMEOUT)
            .user_agent(concat!("TinyWorld/", env!("CARGO_PKG_VERSION")))
            .build()?
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await
    };
    let page = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
        // Drop the address from the error: it holds what the user searched for.
        .and_then(|runtime| runtime.block_on(fetch).map_err(|e| e.without_url().to_string()))
        .map_err(|e| log!("Could not read the YouTube results: {e}"))
        .ok()?;
    first_video(&page).map(|id| crate::playlist::watch_url(&id))
}

/// ID of the first plain video in a results page.
fn first_video(page: &str) -> Option<String> {
    let (_, data) = page.split_once(DATA_START)?;
    let (data, _) = data.split_once(DATA_END)?;
    let data: Value = serde_json::from_str(data).ok()?;
    data["contents"]["twoColumnSearchResultsRenderer"]["primaryContents"]["sectionListRenderer"]["contents"]
        .as_array()?
        .iter()
        .filter_map(|section| section["itemSectionRenderer"]["contents"].as_array())
        .flatten()
        .filter_map(|item| item["videoRenderer"]["videoId"].as_str())
        .find(|id| crate::playlist::valid_id(id))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(items: &str) -> String {
        format!(
            r#"<script>var ytInitialData = {{"contents":{{"twoColumnSearchResultsRenderer":{{"primaryContents":{{"sectionListRenderer":{{"contents":[{{"itemSectionRenderer":{{"contents":[{items}]}}}},{{"continuationItemRenderer":{{}}}}]}}}}}}}}}};</script>"#
        )
    }

    #[test]
    fn skips_ads_channels_playlists_and_shorts() {
        let found = first_video(&page(
            r#"{"adSlotRenderer":{"x":{"videoRenderer":{"videoId":"adadadadada"}}}},
               {"channelRenderer":{"channelId":"UC1"}},
               {"lockupViewModel":{"contentId":"PL123","contentType":"LOCKUP_CONTENT_TYPE_PLAYLIST"}},
               {"gridShelfViewModel":{"contents":[]}},
               {"videoRenderer":{"videoId":"CL13X-8o4h0"}},
               {"videoRenderer":{"videoId":"P5kiv14_RYo"}}"#,
        ));
        assert_eq!(found.as_deref(), Some("CL13X-8o4h0"));
    }

    #[test]
    fn unusable_pages_give_nothing() {
        assert_eq!(first_video("<html>consent</html>"), None);
        assert_eq!(first_video("var ytInitialData = {broken;</script>"), None);
        assert_eq!(first_video(&page("")), None);
        assert_eq!(first_video(&page(r#"{"videoRenderer":{"videoId":"../bad"}}"#)), None);
    }

    #[test]
    fn only_results_pages_are_fetched() {
        assert_eq!(first_result("https://www.google.com/search?q=a"), None);
        assert_eq!(first_result("https://www.youtube.com"), None);
    }

    /// Needs a network: `cargo test -p tinyworld-backend real_search -- --ignored --nocapture`.
    #[test]
    #[ignore = "needs a network connection"]
    fn real_search() {
        for query in ["lofi", "h%C3%B2a+minzy"] {
            println!("{query}: {:?}", first_result(&results_url(query)));
        }
    }
}
