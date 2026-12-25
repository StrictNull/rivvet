//! Text where the space in front of a line says what it belongs to. That is all of YAML that pnpm and Yarn use in
//! their lock files, so we do not need a full YAML reader, which is a large thing to give a file we do not trust.

#[derive(Debug, Default)]
pub struct Line<'a> {
    pub text: &'a str,
    pub children: Vec<Line<'a>>,
}

/// Lines deeper than this do not exist in a real lock file.
const DEEPEST: usize = 32;

pub fn read(text: &str) -> Vec<Line<'_>> {
    // The first one is the file itself. Each one holds how far in it starts.
    let mut open: Vec<(usize, Line)> = vec![(0, Line::default())];
    for raw in text.lines() {
        let text = raw.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let depth = raw.len() - raw.trim_start().len() + 1;
        close(&mut open, depth);
        if open.len() < DEEPEST {
            open.push((
                depth,
                Line {
                    text,
                    children: Vec::new(),
                },
            ));
        }
    }
    close(&mut open, 1);
    open.pop().map(|(_, file)| file.children).unwrap_or_default()
}

fn close(open: &mut Vec<(usize, Line)>, depth: usize) {
    while open.len() > 1 && open[open.len() - 1].0 >= depth {
        if let (Some((_, done)), Some((_, above))) = (open.pop(), open.last_mut()) {
            above.children.push(done);
        }
    }
}

impl<'a> Line<'a> {
    /// `key: value`, or `key value` as in the first version of Yarn. Without quotes.
    pub fn pair(&self) -> (&'a str, &'a str) {
        let (key, value) = match self.text.strip_prefix(['"', '\'']) {
            Some(rest) => rest.split_once(['"', '\'']).unwrap_or((rest, "")),
            None => match self.text.split_once(": ") {
                Some(pair) => pair,
                None => match self.text.strip_suffix(':') {
                    Some(key) => (key, ""),
                    None => self.text.split_once(' ').unwrap_or((self.text, "")),
                },
            },
        };
        (key, value.trim_start_matches(':').trim().trim_matches(['"', '\'']))
    }

    pub fn child(&self, key: &str) -> Option<&Line<'a>> {
        self.children.iter().find(|line| line.pair().0 == key)
    }

    pub fn value(&self, key: &str) -> Option<&'a str> {
        self.child(key).map(|line| line.pair().1)
    }
}
