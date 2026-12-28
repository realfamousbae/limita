use std::num::NonZeroUsize;
use std::path::PathBuf;

use crossterm::event::KeyCode;
use jiff::civil::Date;

use super::{Cmd, Edit, Page};
use crate::app::App;
use crate::model::{Period, Profile, Span};

const INPUT_BYTE_LIMIT: usize = 4096;

impl App {
    pub fn edit_label(&self, edit: Edit) -> &'static str {
        match edit {
            Edit::Profile | Edit::Name(_) => self.t("Название профиля", "Profile name"),
            Edit::Email(_) => "Git email",
            Edit::Root => self.t("Путь к папке", "Folder path"),
            Edit::Exclude => self.t("Исключить папку", "Exclude folder"),
            Edit::Range => self.t("ГГГГ-ММ-ДД..ГГГГ-ММ-ДД", "YYYY-MM-DD..YYYY-MM-DD"),
            Edit::DiffLimit => self.t(
                "Строки diff · пусто для 5 000",
                "Diff lines · blank for 5 000",
            ),
        }
    }

    pub(super) fn begin_edit(&mut self, field: Edit) {
        let value = match field {
            Edit::Name(index) => self.settings.profiles[index].name.clone(),
            _ => String::new(),
        };
        self.input = Some((field, value));
    }

    pub(super) fn edit_key(&mut self, code: KeyCode) {
        let Some((_, value)) = self.input.as_mut() else {
            return;
        };

        match code {
            KeyCode::Esc => self.input = None,
            KeyCode::Enter => self.submit(),
            KeyCode::Char(c) if !c.is_control() && value.len() < INPUT_BYTE_LIMIT => value.push(c),
            KeyCode::Backspace => {
                value.pop();
            }
            _ => {}
        }
    }

    fn submit(&mut self) {
        let Some((field, raw)) = self.input.take() else {
            return;
        };

        if let Err(message) = self.apply_input(field, raw.trim()) {
            self.notice = Some(message);
            self.input = Some((field, raw));
        }
    }

    fn apply_input(&mut self, field: Edit, value: &str) -> Result<(), &'static str> {
        match field {
            Edit::DiffLimit => {
                self.settings.diff_line_limit = self.parse_diff_limit(value)?;
            }
            Edit::Root | Edit::Exclude => self.add_folder(field, value)?,
            Edit::Range => {
                let span = parse_range(value).ok_or_else(|| {
                    self.t("Проверьте даты и их порядок", "Check dates and their order")
                })?;

                self.command(Cmd::Period(Period::Custom(span)));
                return Ok(());
            }
            Edit::Email(index) => self.add_email(index, value)?,
            Edit::Profile | Edit::Name(_) if value.is_empty() => {
                return Err(self.t("Укажите название", "Enter a name"));
            }
            Edit::Name(index) => self.settings.profiles[index].name = value.into(),
            Edit::Profile => {
                let index = self.settings.profiles.len();
                self.settings.profiles.push(Profile {
                    name: value.into(),
                    ..Profile::default()
                });

                self.open(Page::Profile(index));
                return Ok(());
            }
        }

        self.reload();
        Ok(())
    }

    fn add_folder(&mut self, field: Edit, value: &str) -> Result<(), &'static str> {
        let Some(path) = folder(value) else {
            return Err(self.t("Папка не найдена", "Folder not found"));
        };

        let paths = if matches!(field, Edit::Root) {
            &mut self.settings.roots
        } else {
            &mut self.settings.excluded
        };
        if !paths.contains(&path) {
            paths.push(path);
        }

        Ok(())
    }

    fn parse_diff_limit(&self, value: &str) -> Result<Option<NonZeroUsize>, &'static str> {
        if value.is_empty() {
            return Ok(None);
        }

        let limit = value.parse().map_err(|_| {
            self.t(
                "Введите целое число больше нуля",
                "Enter a positive integer",
            )
        })?;
        Ok(Some(limit))
    }

    fn add_email(&mut self, index: usize, value: &str) -> Result<(), &'static str> {
        if !value.contains('@') || value.contains(char::is_whitespace) {
            return Err(self.t("Нужен адрес Git", "Enter a Git email"));
        }

        let emails = &mut self.settings.profiles[index].emails;
        if !emails.iter().any(|email| email.eq_ignore_ascii_case(value)) {
            emails.push(value.into());
        }

        Ok(())
    }
}

fn folder(value: &str) -> Option<PathBuf> {
    if value.is_empty() {
        return None;
    }

    let expanded = if let Some(tail) = value.strip_prefix("~/")
        && let Some(home) = dirs::home_dir()
    {
        home.join(tail)
    } else {
        PathBuf::from(value)
    };

    let path = expanded.canonicalize().ok()?;
    path.is_dir().then_some(path)
}

fn parse_range(value: &str) -> Option<Span> {
    let (begin, finish) = value.split_once("..").or_else(|| value.split_once(' '))?;
    let start = Date::strptime("%Y-%m-%d", begin.trim()).ok()?;
    let end = Date::strptime("%Y-%m-%d", finish.trim()).ok()?;

    (start <= end).then_some(Span { start, end })
}
