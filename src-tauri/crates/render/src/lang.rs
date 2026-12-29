//! 介面的語言。三種文字寫在一起，少寫一種就不能編譯：
//! 固定的用 tr(["中文", "English", "日本語"])，有數字要填的用 say!。

use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    Zh,
    En,
    Ja,
}

/// 代號和語言自己的名稱；設定和安裝畫面都用這份
pub const LANGS: [(&str, &str, Lang); 3] = [
    ("zh", "繁體中文", Lang::Zh),
    ("en", "English", Lang::En),
    ("ja", "日本語", Lang::Ja),
];

#[cfg(not(any(test, feature = "testing")))]
mod store {
    use super::Lang;
    use std::sync::RwLock;

    static NOW: RwLock<Lang> = RwLock::new(Lang::Zh);

    pub fn get() -> Lang {
        *NOW.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn put(lang: Lang) {
        *NOW.write().unwrap_or_else(|e| e.into_inner()) = lang;
    }
}

/// 測試同時在好幾個執行緒上跑，各記各的才不會互相影響
#[cfg(any(test, feature = "testing"))]
mod store {
    use super::Lang;
    use std::cell::Cell;

    thread_local!(static NOW: Cell<Lang> = const { Cell::new(Lang::Zh) });

    pub fn get() -> Lang {
        NOW.get()
    }

    pub fn put(lang: Lang) {
        NOW.set(lang);
    }
}

pub fn now() -> Lang {
    store::get()
}

/// choice 是 zh、en 或 ja；其他（auto）照 Windows 的顯示語言
pub fn set(choice: &str) {
    let known = LANGS.iter().find(|l| l.0 == choice);
    store::put(known.map_or_else(system, |l| l.2));
}

/// 目前語言的代號
pub fn code() -> &'static str {
    LANGS.iter().find(|l| l.2 == now()).map_or("zh", |l| l.0)
}

fn system() -> Lang {
    speaks(unsafe { GetUserDefaultUILanguage() })
}

/// 低 10 位元是語言，其他是地區。沒有翻譯的語言用英文
fn speaks(id: u16) -> Lang {
    match id & 0x3ff {
        0x04 => Lang::Zh,
        0x11 => Lang::Ja,
        _ => Lang::En,
    }
}

pub fn tr([zh, en, ja]: [&'static str; 3]) -> &'static str {
    match now() {
        Lang::Zh => zh,
        Lang::En => en,
        Lang::Ja => ja,
    }
}

#[macro_export]
macro_rules! say {
    ($zh:literal, $en:literal, $ja:literal $(, $arg:expr)* $(,)?) => {
        match $crate::lang::now() {
            $crate::lang::Lang::Zh => format!($zh $(, $arg)*),
            $crate::lang::Lang::En => format!($en $(, $arg)*),
            $crate::lang::Lang::Ja => format!($ja $(, $arg)*),
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_without_a_translation_fall_back_to_english() {
        assert_eq!(speaks(0x0404), Lang::Zh); // 台灣
        assert_eq!(speaks(0x0804), Lang::Zh); // 中國
        assert_eq!(speaks(0x0411), Lang::Ja);
        assert_eq!(speaks(0x0409), Lang::En);
        assert_eq!(speaks(0x0407), Lang::En); // 德文
    }

    #[test]
    fn the_choice_wins_over_the_system() {
        for (code, _, lang) in LANGS {
            set(code);
            assert_eq!((now(), super::code()), (lang, code));
        }
        set("auto");
        assert_eq!(now(), system());
    }
}
