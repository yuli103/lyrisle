//! 字體選擇。中文字型缺的字會往後找；日文歌另外排順序，漢字字形才會正確。
//! 名稱以 Lyrics 開頭的字型在 fonts/，來源與授權見 fonts/LICENSE。

use crate::{
    lang::{self, Lang},
    tactical::{self, Skin},
};
use std::{cell::RefCell, path::Path};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::Graphics::DirectWrite::*,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub family: &'static str,
    pub weight: i32,
    /// 缺字時依序改用這些
    pub others: &'static [&'static str],
    pub japanese: bool,
}

const PLAIN: Face = Face {
    family: "Segoe UI",
    weight: 400,
    others: &["Microsoft JhengHei UI", "Yu Gothic UI"],
    japanese: false,
};

const PLAIN_JAPANESE: Face = Face {
    others: &["Yu Gothic UI", "Meiryo", "Microsoft JhengHei UI"],
    japanese: true,
    ..PLAIN
};

/// 戰術介面的編號和標籤，筆畫的轉角是斜切的
pub const TECH: Face = Face {
    family: "Lyrics Signal",
    weight: 400,
    others: &["Bahnschrift", "Segoe UI"],
    japanese: false,
};

/// 工具列和一般文字
pub fn plain() -> Face {
    match lang::now() {
        now if tactical::skin() != Skin::Glass => face("tactical", now == Lang::Ja),
        Lang::Ja => PLAIN_JAPANESE,
        _ => PLAIN,
    }
}

/// 設定視窗和卡片的標題
pub fn title() -> Face {
    let name = match tactical::skin() {
        Skin::Glass => "mincho",
        _ => "tactical",
    };
    face(name, lang::now() == Lang::Ja)
}

/// name 是設定裡的字體名稱，選項清單在 tray.rs
pub fn face(name: &str, japanese: bool) -> Face {
    let (family, weight, others): (_, _, &[&str]) = match (name, japanese) {
        ("mincho", false) => ("Lyrics Mincho TC", 400, &["Lyrics Mincho JP", "PMingLiU"]),
        ("mincho" | "auto", true) => ("Lyrics Mincho JP", 400, &["Lyrics Mincho TC", "Yu Mincho"]),
        ("round", false) => (
            "Lyrics Round TC",
            400,
            &["Lyrics Round JP", "Microsoft JhengHei UI"],
        ),
        ("round", true) => ("Lyrics Round JP", 400, &["Lyrics Round TC", "Yu Gothic UI"]),
        ("kai", false) => ("Lyrics Kai TC", 400, &["Lyrics Kai JP", "DFKai-SB"]),
        ("kai", true) => ("Lyrics Kai JP", 400, &["Lyrics Kai TC"]),
        ("hand", false) => ("Lyrics Hand TC", 400, &["Lyrics Hand JP", "DFKai-SB"]),
        // 英文和數字先用斜切的那一份，漢字和假名往後找
        ("tactical", false) => (
            "Lyrics Signal",
            400,
            &[
                "Lyrics Signal TC",
                "Lyrics Signal JP",
                "Microsoft JhengHei UI",
            ],
        ),
        ("tactical", true) => (
            "Lyrics Signal",
            400,
            &["Lyrics Signal JP", "Lyrics Signal TC", "Yu Gothic UI"],
        ),
        ("hand", true) => ("Lyrics Hand JP", 400, &["Lyrics Hand TC"]),
        (_, true) => ("Segoe UI", 700, &["Yu Gothic UI", "Meiryo"]),
        (_, false) => ("Segoe UI", 700, &["Microsoft JhengHei UI"]),
    };
    Face {
        family,
        weight,
        others,
        japanese,
    }
}

pub struct Fonts {
    pub dwrite: IDWriteFactory5,
    /// 系統字型加上隨程式附的字型
    collection: IDWriteFontCollection1,
    fallbacks: RefCell<Vec<(Face, IDWriteFontFallback)>>,
}

impl Fonts {
    /// 某個字型檔讀不到時，只是改用系統字型，不影響執行
    pub fn new(folder: &Path) -> Result<Self> {
        unsafe {
            let dwrite: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let builder: IDWriteFontSetBuilder1 = dwrite.CreateFontSetBuilder()?;
            for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                let file = file.path();
                if file.extension().is_some_and(|e| e == "ttf") {
                    let added = dwrite
                        .CreateFontFileReference(&HSTRING::from(file.as_path()), None)
                        .and_then(|f| builder.AddFontFile(&f));
                    if let Err(e) = added {
                        eprintln!("讀不到字型 {}：{e}", file.display());
                    }
                }
            }
            builder.AddFontSet(&dwrite.GetSystemFontSet()?)?;
            Ok(Self {
                collection: dwrite.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?,
                fallbacks: RefCell::default(),
                dwrite,
            })
        }
    }

    pub fn has(&self, family: &str) -> bool {
        let (mut index, mut exists) = (0, false.into());
        let found = unsafe {
            self.collection
                .FindFamilyName(&HSTRING::from(family), &mut index, &mut exists)
        };
        found.is_ok() && exists.as_bool()
    }

    pub fn format(&self, face: &Face, size: f32) -> Result<IDWriteTextFormat> {
        unsafe {
            self.dwrite.CreateTextFormat(
                &HSTRING::from(face.family),
                &self.collection,
                DWRITE_FONT_WEIGHT(face.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                locale(face),
            )
        }
    }

    pub fn fallback(&self, face: &Face) -> Result<IDWriteFontFallback> {
        if let Some((_, found)) = self.fallbacks.borrow().iter().find(|(f, _)| f == face) {
            return Ok(found.clone());
        }
        let everything = [DWRITE_UNICODE_RANGE {
            first: 0,
            last: 0x10ffff,
        }];
        let made = unsafe {
            let builder = self.dwrite.CreateFontFallbackBuilder()?;
            for name in face.others.iter().filter(|name| self.has(name)) {
                let name = HSTRING::from(*name);
                let names = [name.as_ptr()];
                builder.AddMapping(
                    &everything,
                    &names,
                    &self.collection,
                    locale(face),
                    None,
                    1.0,
                )?;
            }
            builder.AddMappings(&self.dwrite.GetSystemFontFallback()?)?;
            builder.CreateFontFallback()?
        };
        self.fallbacks.borrow_mut().push((*face, made.clone()));
        Ok(made)
    }
}

fn locale(face: &Face) -> PCWSTR {
    if face.japanese {
        w!("ja")
    } else {
        w!("zh-Hant")
    }
}
