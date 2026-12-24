//! «Что нового»: изменения между двумя версиями — в окошке Axiom, а не на GitHub.
//!
//! Выпуски описаны в `CHANGELOG.md` (раздел `## X.Y.Z — дата` на версию), его
//! берём из main: там разделы всех вышедших стабильных версий. Исторические
//! заметки старых бета-сборок сохраняются только для совместимости со старыми профилями.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use super::{Version, base_url};
#[cfg(not(windows))]
use super::{curl, curl_error};

/// Больше разделов в окошке не нужно: всё остальное — на GitHub.
const MAX_SECTIONS: usize = 12;

/// Какие изменения показать.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    /// Что принесёт доступное обновление.
    Next,
    /// Что нового в установленной версии.
    Current,
}

/// Изменения после `from` до `to` включительно. Без `from` — только сама `to`:
/// раздел выпуска или вся бета после выпуска.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub from: Option<Version>,
    pub to: Version,
}

impl Range {
    fn has(&self, v: Version) -> bool {
        v <= self.to
            && match self.from {
                Some(from) => v > from,
                // Бета без прежней версии — вся бета после своего выпуска.
                None => {
                    v == self.to
                        || (v.is_beta() && (v.0, v.1, v.2) == (self.to.0, self.to.1, self.to.2))
                }
            }
    }

    /// Есть ли в диапазоне выпуски (их описывает CHANGELOG.md).
    fn has_releases(&self) -> bool {
        let release = Version::new(self.to.0, self.to.1, self.to.2, None);
        match self.from {
            Some(from) => release > from,
            None => !self.to.is_beta(),
        }
    }
}

/// Раздел окошка: версия и её изменения.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Section {
    /// `0.6.1 — 26 ноября 2026` или `Бета-версия 0.6.1-beta.140`.
    pub title: String,
    /// Абзацы и списки (`- `, вложенные `  - `), внутри — `**жирный**` и `` `код` ``.
    pub text: String,
}

/// Скачивает и выбирает изменения.
pub fn fetch(range: Range) -> Result<Vec<Section>> {
    let changelog = range
        .has_releases()
        .then(|| get(&format!("{}/raw/main/CHANGELOG.md", base_url())));
    let changelog = changelog.transpose()?;
    Ok(select(changelog.as_deref(), range))
}

#[cfg(windows)]
fn get(url: &str) -> Result<String> {
    let response = super::winhttp::Response::get(url, true, None, 30)
        .context("не удалось загрузить список изменений")?;
    response.require_success()?;
    Ok(String::from_utf8_lossy(&response.body(1024 * 1024)?).into_owned())
}

#[cfg(not(windows))]
fn get(url: &str) -> Result<String> {
    let out = curl()
        .args([
            "--fail",
            "--location",
            "--max-time",
            "30",
            "--max-filesize",
            "1048576",
        ])
        .arg(url)
        .output()
        .context("не удалось запустить curl")?;
    if !out.status.success() {
        return Err(curl_error(&out));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Разделы выпусков из диапазона, новые сверху.
pub fn select(changelog: Option<&str>, range: Range) -> Vec<Section> {
    let mut out = Vec::new();
    if range.has_releases()
        && let Some(changelog) = changelog
    {
        out.extend(
            releases(changelog)
                .into_iter()
                .filter(|(v, _)| range.has(*v))
                .map(|(_, s)| s),
        );
    }
    out.truncate(MAX_SECTIONS);
    out
}

/// Разделы `## X.Y.Z — дата` из CHANGELOG.md в порядке файла (новые сверху).
fn releases(changelog: &str) -> Vec<(Version, Section)> {
    let mut out = Vec::new();
    let mut current: Option<(Version, String, Vec<&str>)> = None;
    let mut flush = |cur: Option<(Version, String, Vec<&str>)>| {
        if let Some((version, title, body)) = cur {
            out.push((
                version,
                Section {
                    title,
                    text: body.join("\n").trim_matches('\n').to_string(),
                },
            ));
        }
    };
    for line in changelog.lines() {
        let line = line.trim_end();
        if let Some(head) = line.strip_prefix("## ") {
            flush(current.take());
            current = head
                .split_whitespace()
                .next()
                .and_then(Version::parse)
                .filter(|v| !v.is_beta())
                .map(|v| (v, head.trim().to_string(), Vec::new()));
        } else if line.starts_with("# ") {
            flush(current.take());
        } else if let Some((_, _, body)) = current.as_mut() {
            body.push(line);
        }
    }
    flush(current);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str = "# Что нового в Axiom\r\n\r\nВступление.\r\n\r\n\
## 0.6.1 — 26 ноября 2026\r\n\r\nИсправления.\r\n\r\n- **Сайты без сна.** Текст.\r\n  - вложенный\r\n\r\n\
## 0.6.0 — 26 ноября 2026\r\n\r\n- **Островок.** Чёлка.\r\n\r\n\
## 0.5.5 — 25 ноября 2026\r\n\r\n- Внутренние изменения.\r\n";

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap_or_else(|| panic!("не версия: {s}"))
    }

    fn range(from: Option<&str>, to: &str) -> Range {
        Range {
            from: from.map(v),
            to: v(to),
        }
    }

    fn titles(sections: &[Section]) -> Vec<&str> {
        sections.iter().map(|s| s.title.as_str()).collect()
    }

    #[test]
    fn reads_changelog_sections() {
        let all = releases(CHANGELOG);
        let versions: Vec<String> = all.iter().map(|(v, _)| v.to_string()).collect();
        assert_eq!(versions, ["0.6.1", "0.6.0", "0.5.5"]);
        assert_eq!(all[0].1.title, "0.6.1 — 26 ноября 2026");
        assert_eq!(
            all[0].1.text,
            "Исправления.\n\n- **Сайты без сна.** Текст.\n  - вложенный"
        );
        assert_eq!(all[2].1.text, "- Внутренние изменения.");
    }

    #[test]
    fn update_between_releases_shows_every_version_in_between() {
        let s = select(Some(CHANGELOG), range(Some("0.5.5"), "0.6.1"));
        assert_eq!(
            titles(&s),
            ["0.6.1 — 26 ноября 2026", "0.6.0 — 26 ноября 2026"]
        );
        let s = select(Some(CHANGELOG), range(None, "0.6.0"));
        assert_eq!(titles(&s), ["0.6.0 — 26 ноября 2026"]);
    }
}
