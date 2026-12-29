//! 找清晰的封面。
//!
//! 瀏覽器只給 Windows 邊長 150 點以內的小圖，放大會糊。這裡用歌名和歌手到 Apple 的
//! 公開目錄找同一張圖的大尺寸，並和小圖比對，長得不一樣就不用。

use crate::net;
use serde::Deserialize;
use std::collections::VecDeque;
use windows::{
    core::Result,
    Win32::{
        Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
            WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
            WICDecodeMetadataCacheOnDemand,
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        },
    },
};

/// 邊長小於這個值才另外找；Spotify 給的是 300
const SMALL: u32 = 200;
/// 比對時縮成邊長這麼多點
const SIDE: u32 = 16;
/// 平均每個顏色差多少以內算同一張（最大 255）；同一張圖壓縮和縮放後只差一點點
const SAME: f64 = 8.0;
/// 每個地區最多比對幾張
const CANDIDATES: usize = 5;
const REMEMBERED: usize = 8;

/// 最近找過的：小圖 → 大圖。同一張專輯連著播時不用再找，也不會先糊一下
#[derive(Default)]
pub struct Found(VecDeque<(Vec<u8>, Vec<u8>)>);

impl Found {
    pub fn get(&self, small: &[u8]) -> Option<&Vec<u8>> {
        self.0.iter().find(|(s, _)| s == small).map(|(_, b)| b)
    }

    pub fn add(&mut self, small: Vec<u8>, sharp: Vec<u8>) {
        self.0.retain(|(s, _)| *s != small);
        self.0.push_back((small, sharp));
        if self.0.len() > REMEMBERED {
            self.0.pop_front();
        }
    }
}

pub fn is_small(image: &[u8]) -> bool {
    size(image).is_ok_and(|(w, h)| w.max(h) < SMALL)
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Reply {
    results: Vec<Item>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Item {
    artwork_url100: String,
}

/// 各地區的目錄不同，先找最可能有這首歌的
fn countries(text: &str) -> [&'static str; 3] {
    let has = |from: char, to: char| text.chars().any(|c| (from..=to).contains(&c));
    if has('\u{3040}', '\u{30ff}') {
        ["JP", "TW", "US"]
    } else if has('\u{ac00}', '\u{d7af}') {
        ["KR", "TW", "US"]
    } else {
        ["TW", "JP", "US"]
    }
}

fn search_url(title: &str, artist: &str, country: &str) -> Option<String> {
    let term = format!("{title} {artist}");
    let params = [
        ("term", term.as_str()),
        ("media", "music"),
        ("entity", "song"),
        ("limit", "15"),
        ("country", country),
    ];
    let url = reqwest::Url::parse_with_params("https://itunes.apple.com/search", params);
    url.ok().map(String::from)
}

/// 搜尋結果裡不重複的封面網址
fn covers(text: &str) -> Vec<String> {
    let reply: Reply = serde_json::from_str(text).unwrap_or_default();
    let mut urls: Vec<String> = Vec::new();
    for Item { artwork_url100 } in reply.results {
        if !artwork_url100.is_empty() && !urls.contains(&artwork_url100) {
            urls.push(artwork_url100);
        }
    }
    urls.truncate(CANDIDATES);
    urls
}

/// 網址最後一段是尺寸；原圖沒那麼大時會給原圖的大小
fn large(url: &str) -> Option<String> {
    let (path, last) = url.rsplit_once('/')?;
    last.starts_with("100x100")
        .then(|| format!("{path}/1000x1000bb.jpg"))
}

/// 找同一張封面的大圖；找不到、連不上或長得不一樣都是 None
pub async fn find(
    client: &reqwest::Client,
    title: &str,
    artist: &str,
    small: &[u8],
) -> Option<Vec<u8>> {
    let mut seen = Vec::new();
    for country in countries(&format!("{title}{artist}")) {
        let url = search_url(title, artist, country)?;
        let reply = net::get(client, &url).await.ok()?;
        if reply.status != 200 {
            return None; // 查得太頻繁時會被擋，這首就算了
        }
        let mut best: Option<(f64, String)> = None;
        for url in covers(&reply.text) {
            if seen.contains(&url) {
                continue;
            }
            let Ok(image) = net::image(client, &url).await else {
                continue;
            };
            seen.push(url.clone());
            let Some(gap) = difference(small, &image) else {
                continue;
            };
            if gap <= SAME && best.as_ref().is_none_or(|(least, _)| gap < *least) {
                best = Some((gap, url));
            }
        }
        if let Some((_, url)) = best {
            return net::image(client, &large(&url)?).await.ok();
        }
    }
    None
}

// ---------- 圖片 ----------

/// 兩張圖平均差多少；讀不出來是 None
fn difference(a: &[u8], b: &[u8]) -> Option<f64> {
    let (a, b) = (tiny(a).ok()?, tiny(b).ok()?);
    let gaps = a.iter().zip(&b).map(|(a, b)| a.abs_diff(*b) as f64);
    Some(gaps.sum::<f64>() / a.len() as f64)
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe {
        // 查詢在別的執行緒上跑，不一定準備過 COM
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    }
}

fn size(image: &[u8]) -> Result<(u32, u32)> {
    unsafe {
        let wic = wic()?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(image)?;
        let frame = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        Ok((width, height))
    }
}

/// 縮到很小的圖，每點是藍、綠、紅
fn tiny(image: &[u8]) -> Result<Vec<u8>> {
    unsafe {
        let wic = wic()?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(image)?;
        let frame = wic
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)?;
        let color = wic.CreateFormatConverter()?;
        color.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&color, SIDE, SIDE, WICBitmapInterpolationModeFant)?;
        let mut pixels = vec![0; (SIDE * SIDE * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), SIDE * 4, &mut pixels)?;
        Ok(pixels
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]])
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 沒有壓縮的 BMP，每點由 color 決定（x、y 是 0 到 1）
    fn picture(side: u32, color: impl Fn(f32, f32) -> [u8; 3]) -> Vec<u8> {
        let row = (side * 3).div_ceil(4) * 4;
        let mut out = b"BM".to_vec();
        for n in [54 + row * side, 0, 54, 40, side, side] {
            out.extend(n.to_le_bytes());
        }
        out.extend([1, 0, 24, 0]);
        out.extend([0; 24]);
        for y in 0..side {
            let mut line: Vec<u8> = (0..side)
                .flat_map(|x| color(x as f32 / side as f32, y as f32 / side as f32))
                .collect();
            line.resize(row as usize, 0);
            out.extend(line);
        }
        out
    }

    fn slope(x: f32, y: f32) -> [u8; 3] {
        [(x * 255.0) as u8, (y * 255.0) as u8, 120]
    }

    #[test]
    fn the_same_picture_matches_at_any_size_and_others_do_not() {
        let small = picture(120, slope);
        assert!(difference(&small, &picture(1000, slope)).unwrap() <= SAME);
        let other = picture(100, |x, y| slope(y, 1.0 - x));
        assert!(difference(&small, &other).unwrap() > SAME);
        assert_eq!(difference(&small, b"not an image"), None);
    }

    #[test]
    fn only_small_covers_need_a_search() {
        assert!(is_small(&picture(150, slope)));
        assert!(!is_small(&picture(300, slope)));
        assert!(!is_small(b"not an image"));
    }

    #[test]
    fn reads_search_results() {
        let text = r#"{"resultCount":3,"results":[
            {"artworkUrl100":"https://is1-ssl.mzstatic.com/a/100x100bb.jpg"},
            {"artworkUrl100":"https://is1-ssl.mzstatic.com/a/100x100bb.jpg"},
            {"trackName":"沒有封面"}]}"#;
        let urls = covers(text);
        assert_eq!(urls.len(), 1);
        assert_eq!(
            large(&urls[0]).unwrap(),
            "https://is1-ssl.mzstatic.com/a/1000x1000bb.jpg"
        );
        assert_eq!(large("https://is1-ssl.mzstatic.com/a.jpg"), None);
        assert!(covers("壞的").is_empty());
        assert_eq!(countries("よぞら")[0], "JP");
        assert_eq!(countries("夜空")[0], "TW");
        let url = search_url("A&B", "示範", "TW").unwrap();
        assert!(url.contains("term=A%26B+") && url.contains("country=TW"));
    }

    #[test]
    fn remembers_only_a_few() {
        let mut found = Found::default();
        for i in 0..=REMEMBERED as u8 {
            found.add(vec![i], vec![i, i]);
        }
        assert_eq!(found.get(&[0]), None);
        assert_eq!(found.get(&[1]), Some(&vec![1, 1]));
    }

    /// 拿目錄裡一張 120 點的封面當小圖，看能不能找回大圖；會連網
    #[test]
    #[ignore]
    fn real_catalog() {
        let client = net::client();
        let get = |url: String| {
            let client = client.clone();
            tauri::async_runtime::block_on(async move { net::image(&client, &url).await.unwrap() })
        };
        for (title, artist, country) in [
            ("青春コンプレックス", "結束バンド", "JP"),
            ("小幸運", "田馥甄", "TW"),
            ("Get Lucky", "Daft Punk", "US"),
        ] {
            let found = get(search_url(title, artist, country).unwrap());
            let url = covers(&String::from_utf8(found).unwrap()).remove(0);
            let small = get(url.replace("100x100bb", "120x120bb"));
            assert!(is_small(&small));
            let started = std::time::Instant::now();
            let sharp =
                tauri::async_runtime::block_on(find(&client, title, artist, &small)).unwrap();
            let gap = difference(&small, &sharp).unwrap();
            println!(
                "{title}：{:?}，差 {gap:.2}，花了 {:?}",
                size(&sharp),
                started.elapsed()
            );
            assert!(size(&sharp).unwrap().0 >= 500 && gap <= SAME);
        }
    }

    /// 替現在瀏覽器裡播的歌找封面，看看找不找得到；會連網
    #[test]
    #[ignore]
    fn real_sharp_cover() {
        for (cover, music) in crate::media::covers_now() {
            println!(
                "{} / {}（音樂：{music}）：{:?}",
                cover.title,
                cover.artist,
                size(&cover.image)
            );
            let started = std::time::Instant::now();
            let sharp = tauri::async_runtime::block_on(find(
                &net::client(),
                &cover.title,
                &cover.artist,
                &cover.image,
            ));
            let (size, gap) = (
                sharp.as_ref().map(|s| size(s)),
                sharp.as_ref().and_then(|s| difference(&cover.image, s)),
            );
            println!("  大圖 {size:?}，差 {gap:?}，花了 {:?}", started.elapsed());
        }
    }
}
