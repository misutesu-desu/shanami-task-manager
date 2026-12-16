use super::*;

fn destination(
    key: usize,
    current: Option<usize>,
    rows: usize,
    first: usize,
    span: usize,
) -> Option<usize> {
    let last = rows.checked_sub(1)?;
    let page = span.max(1);
    let current = current.unwrap_or(first).min(last);
    Some(match key {
        0x24 => 0,
        0x23 => last,
        0x21 => current.saturating_sub(page),
        0x22 => (current + page).min(last),
        0x26 => current.saturating_sub(1),
        0x28 => (current + 1).min(last),
        _ => return None,
    })
}
impl App {
    pub fn move_selection(&mut self, key: usize) {
        let span = self.visible_rows().max(1);
        let slots = self.processes().then(|| self.slots());
        let (current, rows, first) = if let Some(slots) = &slots {
            (
                self.list().position(),
                self.list().visible.len(),
                slots
                    .iter()
                    .skip(self.scroll)
                    .flatten()
                    .next()
                    .copied()
                    .unwrap_or(0),
            )
        } else if self.page == 7 {
            (self.focus_row, 6, 0)
        } else {
            (self.focus_row, self.grid.rows.len(), self.scroll)
        };
        let Some(mut index) = destination(key, current, rows, first, span) else {
            return;
        };
        if current.is_none() && matches!(key, 0x26 | 0x28) {
            index = first.min(rows - 1)
        }
        let pos = if let Some(slots) = slots {
            self.list_mut().select(index);
            slots.iter().position(|v| *v == Some(index)).unwrap_or(0)
        } else {
            self.focus_row = Some(index);
            if self.page == 7 {
                return;
            }
            index
        };
        self.scroll = if index == 0 {
            0
        } else {
            self.scroll.min(pos).max((pos + 1).saturating_sub(span))
        };
    }
    pub fn context_menu(&mut self) {
        if self.processes() {
            if self.list().selected.is_some() {
                self.process_menu()
            }
        } else if let Some(index) = self.focus_row
            && matches!(self.page, 3 | 6)
        {
            self.grid_menu(index)
        }
    }
    pub fn setting(&mut self, row: usize) {
        self.focus_row = Some(row);
        match row {
            0 => {
                self.interval = if self.interval >= 1000 {
                    100
                } else {
                    (self.interval + 100).min(1000)
                }
            }
            1 => self.confirm = !self.confirm,
            2 => self.set_top(!self.top),
            3 => {
                if let Some(enabled) = self.login {
                    match shanami_task_manager::windows::startup::login(!enabled) {
                        Ok(()) => {
                            self.login = Some(!enabled);
                            self.error.clear();
                        }
                        Err(e) => {
                            self.login = shanami_task_manager::windows::startup::at_login().ok();
                            self.error = e.to_string();
                        }
                    }
                }
            }
            4 => self.background(updates::run),
            5 => unsafe { PostQuitMessage(0) },
            _ => (),
        }
    }
}
#[test]
fn selection_boundaries() {
    assert_eq!(destination(0x23, None, 0, 0, 5), None);
    assert_eq!(destination(0x23, Some(4), 9, 2, 5), Some(8));
    assert_eq!(destination(0x24, Some(4), 9, 2, 5), Some(0));
    assert_eq!(destination(0x21, Some(2), 9, 2, 5), Some(0));
    assert_eq!(destination(0x22, Some(5), 9, 2, 5), Some(8));
    assert_eq!(destination(0x26, Some(0), 9, 0, 5), Some(0));
    assert_eq!(destination(0x28, Some(8), 9, 0, 5), Some(8));
}
