//! 替畫面下載歌詞和封面。只允許連到用得到的網站。

use lyrics::Reply;
use std::time::Duration;

const HOSTS: [&str; 3] = [
    "lrclib.net",
    "raw.githubusercontent.com",
    "itunes.apple.com",
];
/// Apple 放封面的主機有好幾台
const IMAGES: &str = ".mzstatic.com";
const USER_AGENT: &str = concat!(
    "lyrisle v",
    env!("CARGO_PKG_VERSION"),
    " (personal project)"
);
const MAX_BYTES: u64 = 20 * 1024 * 1024;

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(15))
        .build()
        .expect("無法建立網路連線元件")
}

pub async fn get(client: &reqwest::Client, url: &str) -> Result<Reply, String> {
    let url = check(url)?;
    let reply = client.get(url).send().await.map_err(|e| e.to_string())?;
    if reply.content_length().is_some_and(|n| n > MAX_BYTES) {
        return Err("回應太大".into());
    }
    let status = reply.status().as_u16();
    let text = reply.text().await.map_err(|e| e.to_string())?;
    Ok(Reply { status, text })
}

pub async fn image(client: &reqwest::Client, url: &str) -> Result<Vec<u8>, String> {
    let url = check(url)?;
    let reply = client.get(url).send().await.map_err(|e| e.to_string())?;
    let reply = reply.error_for_status().map_err(|e| e.to_string())?;
    if reply.content_length().is_some_and(|n| n > MAX_BYTES) {
        return Err("圖片太大".into());
    }
    Ok(reply.bytes().await.map_err(|e| e.to_string())?.to_vec())
}

fn check(url: &str) -> Result<reqwest::Url, String> {
    let mut url = reqwest::Url::parse(url).map_err(|e| e.to_string())?;
    if url.scheme() != "https" || !url.host_str().is_some_and(known) {
        return Err(format!("不允許連到 {url}"));
    }
    // 開發時可把請求導到本機的測試伺服器
    if cfg!(debug_assertions) {
        if let Ok(base) = std::env::var("LYRICS_TEST_SERVER") {
            let target = format!("{base}{}?{}", url.path(), url.query().unwrap_or(""));
            url = reqwest::Url::parse(&target).map_err(|e| e.to_string())?;
        }
    }
    Ok(url)
}

fn known(host: &str) -> bool {
    HOSTS.contains(&host) || host.ends_with(IMAGES)
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_allows_known_https_hosts() {
        assert!(super::check("https://lrclib.net/api/get?a=1").is_ok());
        assert!(super::check("https://is1-ssl.mzstatic.com/image/a.jpg").is_ok());
        for bad in [
            "https://mzstatic.com.example.com/",
            "http://lrclib.net/",
            "https://example.com/",
            "https://lrclib.net.example.com/",
            "file:///etc/passwd",
            "壞的",
        ] {
            assert!(super::check(bad).is_err(), "{bad}");
        }
    }
}
