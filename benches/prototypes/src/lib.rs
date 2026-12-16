use std::path::Path;

pub const WIDTH: u32 = 840;
pub const HEIGHT: u32 = 640;
pub const ROWS: usize = 24;
pub const COLUMNS: usize = 60;
pub const TITLE: &str = "Shanami — T04";

pub struct Workload {
    pub rows: Vec<String>,
    pub graph: [f32; COLUMNS],
    pub offset: usize,
}

impl Workload {
    pub fn load(path: impl AsRef<Path>) -> Self {
        let contents = std::fs::read_to_string(path).unwrap();
        let mut lines = contents.lines();
        let graph: Vec<f32> = lines
            .next()
            .unwrap()
            .split_whitespace()
            .map(|v| v.parse().unwrap())
            .collect();
        let rows: Vec<_> = lines.map(String::from).collect();
        assert!(rows.len() > ROWS);
        Self {
            rows,
            graph: graph.try_into().unwrap(),
            offset: 0,
        }
    }
    pub fn advance(&mut self, delta: isize) {
        self.offset = self
            .offset
            .saturating_add_signed(delta)
            .min(self.rows.len() - ROWS);
    }
    pub fn view(&self) -> &[String] {
        &self.rows[self.offset..self.offset + ROWS]
    }
    pub fn marker(&self) -> bool {
        self.offset % 2 == 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_step_changes_marker_and_visible_rows() {
        let mut list = Workload {
            rows: (0..100).map(|n| n.to_string()).collect(),
            graph: [0.; COLUMNS],
            offset: 0,
        };
        list.advance(-1);
        assert_eq!(list.view()[0], "0");
        assert!(!list.marker());
        list.advance(1);
        assert!(list.marker());
        assert_eq!(list.view()[0], "1");
        list.advance(isize::MAX);
        assert_eq!(list.view()[ROWS - 1], "99");
        list.advance(isize::MIN);
        assert_eq!(list.offset, 0);
    }
}
