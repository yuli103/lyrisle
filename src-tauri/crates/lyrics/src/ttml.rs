//! 解析 AMLL／Apple Music 風格的 TTML 逐字歌詞。只取主唱、中文翻譯和羅馬拼音，略過和聲。

use crate::{chinese::to_traditional, pattern, Line, Word};

fn decode(s: &str) -> String {
    pattern!(r"(?i)&(#x[\da-f]+|#[0-9]+|(?-u:\w)+);")
        .replace_all(s, |c: &regex::Captures| {
            let code = &c[1];
            let known = match code {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => code.strip_prefix('#').and_then(|n| {
                    let n = match n.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16),
                        None => n.parse(),
                    };
                    n.ok().and_then(char::from_u32)
                }),
            };
            known.map_or_else(|| c[0].to_string(), String::from)
        })
        .into_owned()
}

fn seconds(v: Option<&str>) -> Option<f64> {
    let v = v.filter(|v| !v.is_empty())?;
    let v = v.strip_suffix('s').unwrap_or(v);
    v.split(':')
        .try_fold(0.0, |sum, part| {
            let part = part.trim();
            let n = if part.is_empty() {
                0.0
            } else {
                part.parse::<f64>().ok()?
            };
            Some(sum * 60.0 + n)
        })
        .filter(|n| n.is_finite())
}

struct Attrs<'a>(&'a str);

impl Attrs<'_> {
    fn begin(&self) -> Option<f64> {
        self.time(pattern!(r#"(?:^|\s)begin\s*=\s*["']([^"']*)["']"#))
    }
    fn end(&self) -> Option<f64> {
        self.time(pattern!(r#"(?:^|\s)end\s*=\s*["']([^"']*)["']"#))
    }
    fn role(&self) -> Role {
        let role = pattern!(r#"(?:^|\s)ttm:role\s*=\s*["']([^"']+)["']"#);
        let chinese = pattern!(r#"(?i)(?:^|\s)xml:lang\s*=\s*["'](?:zh|cmn)\b"#);
        match role.captures(self.0).map(|c| c.get(1).unwrap().as_str()) {
            None => Role::Main,
            Some("x-translation") if chinese.is_match(self.0) => Role::Translation,
            Some("x-roman") => Role::Roman,
            Some(_) => Role::Skip,
        }
    }
    fn time(&self, name: &regex::Regex) -> Option<f64> {
        seconds(name.captures(self.0).map(|c| c.get(1).unwrap().as_str()))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Role {
    Main,
    Translation,
    Roman,
    Skip,
}

struct Span {
    role: Role,
    time: Option<f64>,
    end: Option<f64>,
}

#[derive(Default)]
struct Draft {
    time: Option<f64>,
    end: Option<f64>,
    text: String,
    words: Vec<Word>,
    translation: String,
    roman: String,
}

/// 沒有內容，或只有「//」這種代替符號的不要
fn note(s: &str) -> Option<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.contains(char::is_alphanumeric).then_some(s)
}

impl Draft {
    fn finish(mut self) -> Option<Line> {
        if let Some(last) = self.words.last_mut() {
            last.text.truncate(last.text.trim_end().len());
        }
        let text = if self.words.is_empty() {
            self.text.trim().to_string()
        } else {
            self.words.iter().map(|w| w.text.as_str()).collect()
        };
        let time = self.time.or(self.words.first().map(|w| w.time))?;
        let end = self.end.or(self.words.last().map(|w| w.end));
        (!text.is_empty()).then_some(Line {
            time,
            end,
            text,
            words: (!self.words.is_empty()).then_some(self.words),
            rest: false,
            translation: note(&self.translation).map(|s| to_traditional(&s)),
            roman: note(&self.roman),
        })
    }
}

pub fn parse(xml: &str) -> Vec<Line> {
    let Some(body) = pattern!(r"(?s)<body.*</body>").find(xml) else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    let mut line: Option<Draft> = None;
    let mut stack: Vec<Span> = Vec::new(); // p 裡面目前開著的 span
    let token = pattern!(r"(?s)<!--.*?-->|<(/?)((?-u:[\w:])+)([^>]*?)(/?)>|([^<]+)");
    for m in token.captures_iter(body.as_str()) {
        let get = |i| m.get(i).map_or("", |g| g.as_str());
        let (close, tag, attrs) = (!get(1).is_empty(), get(2), Attrs(get(3)));
        let (alone, text) = (!get(4).is_empty(), get(5));
        if tag == "p" {
            if close {
                lines.extend(line.take().and_then(Draft::finish));
            } else if !alone {
                line = Some(Draft {
                    time: attrs.begin(),
                    end: attrs.end(),
                    ..Default::default()
                });
                stack.clear();
            }
            continue;
        }
        let Some(line) = &mut line else { continue };
        if tag == "span" {
            if close {
                stack.pop();
            } else if !alone {
                stack.push(Span {
                    // 和聲裡面的翻譯是和聲的，不是主唱的
                    role: match stack.last() {
                        Some(s) if s.role != Role::Main => s.role,
                        _ => attrs.role(),
                    },
                    time: attrs.begin(),
                    end: attrs.end(),
                });
            }
        } else if !text.is_empty() {
            let span = stack.last();
            let value = decode(text);
            match span.map_or(Role::Main, |s| s.role) {
                Role::Main => {}
                Role::Translation => line.translation.push_str(&value),
                Role::Roman => line.roman.push_str(&value),
                Role::Skip => {}
            }
            if span.is_some_and(|s| s.role != Role::Main) {
                continue;
            }
            let blank = value.trim().is_empty();
            if blank && value.contains(['\r', '\n']) {
                continue; // 排版用的換行縮排
            }
            line.text.push_str(&value);
            match span.and_then(|s| s.time.zip(s.end)) {
                Some((time, end)) if !blank => line.words.push(Word {
                    time,
                    end: end.max(time + 0.01),
                    text: value,
                }),
                _ => {
                    if let Some(last) = line.words.last_mut() {
                        last.text.push_str(&value);
                    }
                }
            }
        }
    }
    lines.sort_by(|a, b| a.time.total_cmp(&b.time));
    lines
}
