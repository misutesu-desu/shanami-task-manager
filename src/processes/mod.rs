use crate::model::{Identity, Process};
use crate::sampling::Fields;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Group {
    App,
    Background,
    Windows,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub process: Process,
    pub cpu: Option<f64>,
    pub path: String,
    pub publisher: String,
    pub group: Group,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Column {
    Name,
    Pid,
    Cpu,
    Ram,
    Publisher,
    Path,
}
pub const COLUMNS: [Column; 6] = [
    Column::Name,
    Column::Pid,
    Column::Cpu,
    Column::Ram,
    Column::Publisher,
    Column::Path,
];

#[derive(Default, Clone, Debug)]
pub struct Query {
    text: Vec<String>,
    cpu: Option<f64>,
    ram: Option<f64>,
}
fn search_key(text: &str) -> String {
    // Unicode lowercase expands capital dotted I into two code points.
    let mut key = text.to_lowercase();
    if key.contains("i\u{307}") {
        key = key.replace("i\u{307}", "i");
    }
    if key.contains('ı') {
        key = key.replace('ı', "i");
    }
    key
}

impl Query {
    pub fn parse(input: &str) -> Result<Self, String> {
        let mut q = Self::default();
        for token in input.split_whitespace() {
            let word = token.to_lowercase();
            if let Some(value) = word.strip_prefix("cpu>") {
                q.cpu = Some(number(value, token)?.max(q.cpu.unwrap_or(0.)));
            } else if let Some(value) = word.strip_prefix("ram>") {
                let value = value.strip_suffix("mb").ok_or_else(|| token.to_string())?;
                let bytes = number(value, token)? * 1e6;
                if !bytes.is_finite() {
                    return Err(token.to_string());
                }
                q.ram = Some(bytes.max(q.ram.unwrap_or(0.)));
            } else if word.contains(['>', '<', '='])
                || word.starts_with("cpu:")
                || word.starts_with("ram:")
            {
                return Err(token.to_string());
            } else {
                q.text.push(search_key(token));
            }
        }
        Ok(q)
    }
    pub fn required(&self, sort: Column) -> Fields {
        Fields {
            cpu: self.cpu.is_some() || sort == Column::Cpu,
            memory: self.ram.is_some() || sort == Column::Ram,
            publisher: !self.text.is_empty() || sort == Column::Publisher,
            path: !self.text.is_empty() || sort == Column::Path,
        }
    }
    fn matches(&self, row: &Row) -> bool {
        if self
            .cpu
            .is_some_and(|value| row.cpu.is_none_or(|n| n <= value))
            || self.ram.is_some_and(|value| {
                row.process
                    .working_set_bytes
                    .is_none_or(|n| n as f64 <= value)
            })
        {
            return false;
        }
        if self.text.is_empty() {
            return true;
        }
        let fields = [
            search_key(&row.process.name),
            row.process.id.pid.to_string(),
            search_key(&row.publisher),
            search_key(&row.path),
        ];
        self.text
            .iter()
            .all(|term| fields.iter().any(|field| field.contains(term)))
    }
}
fn number(value: &str, token: &str) -> Result<f64, String> {
    if !value.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        || value.starts_with('.')
        || value.ends_with('.')
    {
        return Err(token.to_string());
    }
    value
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| token.to_string())
}

pub struct List {
    pub rows: Vec<Row>,
    pub visible: Vec<usize>,
    pub selected: Option<Identity>,
    pub sort: Column,
    pub descending: bool,
    pub grouped: bool,
    pub columns: u8,
    pub query: Query,
}
impl List {
    pub fn new(grouped: bool) -> Self {
        Self {
            rows: vec![],
            visible: vec![],
            selected: None,
            sort: Column::Name,
            descending: false,
            grouped,
            columns: if grouped { 15 } else { 31 },
            query: Query::default(),
        }
    }
    pub fn refresh(&mut self, rows: Vec<Row>) {
        self.rows = rows;
        self.rebuild();
    }
    pub fn rebuild(&mut self) {
        self.visible.clear();
        self.visible.extend(
            self.rows
                .iter()
                .enumerate()
                .filter_map(|(i, r)| self.query.matches(r).then_some(i)),
        );
        let rows = &self.rows;
        let keys: Vec<_> = rows
            .iter()
            .map(|r| match self.sort {
                Column::Name => r.process.name.to_lowercase(),
                Column::Publisher => r.publisher.to_lowercase(),
                Column::Path => r.path.to_lowercase(),
                _ => String::new(),
            })
            .collect();
        self.visible.sort_unstable_by(|&i, &j| {
            let (a, b) = (&rows[i], &rows[j]);
            let group = if self.grouped {
                a.group.cmp(&b.group)
            } else {
                Ordering::Equal
            };
            group
                .then_with(|| match self.sort {
                    Column::Cpu => compare(a.cpu, b.cpu, self.descending),
                    Column::Ram => compare(
                        a.process.working_set_bytes,
                        b.process.working_set_bytes,
                        self.descending,
                    ),
                    Column::Pid => compare(
                        Some(a.process.id.pid),
                        Some(b.process.id.pid),
                        self.descending,
                    ),
                    _ => compare(
                        (!keys[i].is_empty()).then_some(&keys[i]),
                        (!keys[j].is_empty()).then_some(&keys[j]),
                        self.descending,
                    ),
                })
                .then(a.process.id.cmp(&b.process.id))
        });
        if self.selected.is_some() && self.position().is_none() {
            self.selected = None
        }
    }
    pub fn at(&self, index: usize) -> Option<&Row> {
        self.visible.get(index).map(|&n| &self.rows[n])
    }
    pub fn position(&self) -> Option<usize> {
        let id = self.selected?;
        self.visible
            .iter()
            .position(|&n| self.rows[n].process.id == id)
    }
    pub fn select(&mut self, index: usize) {
        self.selected = self.at(index).map(|r| r.process.id);
    }
    pub fn fields(&self) -> Fields {
        Fields {
            cpu: self.columns & 4 != 0,
            memory: self.columns & 8 != 0,
            publisher: self.columns & 16 != 0,
            path: self.columns & 32 != 0,
        }
    }
}
fn compare<T: PartialOrd>(a: Option<T>, b: Option<T>, desc: bool) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => {
            let order = a.partial_cmp(&b).unwrap_or(Ordering::Equal);
            if desc { order.reverse() } else { order }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}
