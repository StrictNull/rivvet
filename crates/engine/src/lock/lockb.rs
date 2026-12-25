//! `bun.lockb`, the binary format that Bun used before version 1.2, and still writes when somebody asks for it. Nobody has written it down, so this comes from
//! looking at real files. The first part is a table of packages, with one column after the other. Then come lists:
//! trees, two lists of numbers, needs, texts and the letters of all names.

use crate::{Ecosystem::Npm, graph::Graph};

const START: &[u8] = b"#!/usr/bin/env bun\nbun-lockfile-format-v0\n";

/// The bytes that each package has in a column, in the order of the file: its name, a hash, where it comes from,
/// its needs, the packages that answer them, details, programs and scripts.
const COLUMNS: [usize; 8] = [8, 8, 64, 8, 8, 88, 20, 49];
/// The third version of the format has room for larger numbers in the versions of packages.
const WIDER_ORIGIN: usize = 72;
const NAME: usize = 0;
const ORIGIN: usize = 2;
const NEEDS: usize = 3;
const ANSWERS: usize = 4;
const NEED: usize = 26;

/// The marks for where a package comes from.
const PROJECT: u8 = 1;
const REGISTRY: u8 = 2;
const WORKSPACE: u8 = 72;

/// The marks on a need.
const OPTIONAL: u8 = 1 << 2;
const DEV: u8 = 1 << 3;
const PEER: u8 = 1 << 4;

pub fn read(file: &[u8]) -> Result<Graph, String> {
    read_checked(file).ok_or_else(|| "I do not understand this bun.lockb. Run bun install --save-text-lockfile".into())
}

fn read_checked(file: &[u8]) -> Option<Graph> {
    let rest = file.strip_prefix(START)?;
    // After the version come 32 bytes of hash, the length, and then the table: rows, alignment, columns, start, end.
    let mut sizes = COLUMNS;
    match number(rest, 0)? {
        2 => {}
        3 => sizes[ORIGIN] = WIDER_ORIGIN,
        _ => return None,
    }
    let wide = sizes[ORIGIN] == WIDER_ORIGIN;
    let table = START.len() + 4 + 32 + 8;
    let long = |at: usize| usize::try_from(u64::from_le_bytes(file.get(at..at.checked_add(8)?)?.try_into().ok()?)).ok();
    let (rows, columns, start, end) = (long(table)?, long(table + 16)?, long(table + 24)?, long(table + 32)?);
    let row: usize = sizes.iter().sum();
    if columns != COLUMNS.len() || end.checked_sub(start)? != rows.checked_mul(row)? || end > file.len() {
        return None;
    }
    let cell = |column: usize, index: usize| {
        let before: usize = sizes[..column].iter().sum();
        let at = start + before * rows + sizes[column] * index;
        file.get(at..at + sizes[column])
    };

    let mut lists = Vec::new();
    let mut at = end;
    for _ in 0..6 {
        let (from, to) = (long(at)?, long(at + 8)?);
        lists.push(file.get(from..to)?);
        at = to;
    }
    let [_, _, answers, needs, _, letters] = lists[..] else {
        return None;
    };
    let text = |place: &[u8]| -> Option<String> {
        // Up to eight letters are in the place itself. Longer names are among the letters.
        let bytes = if place.get(7)? & 0x80 == 0 {
            place.get(..8)?.split(|byte| *byte == 0).next()?
        } else {
            let (from, length) = (number(place, 0)? as usize, (number(place, 4)? & 0x7fff_ffff) as usize);
            letters.get(from..from.checked_add(length)?)?
        };
        String::from_utf8(bytes.to_vec()).ok()
    };

    let mut graph = Graph::default();
    let mut places = vec![None; rows];
    for (index, place) in places.iter_mut().enumerate() {
        let (name, origin) = (text(cell(NAME, index)?)?, cell(ORIGIN, index)?);
        match origin[0] {
            REGISTRY => {
                let part = |index: usize| match wide {
                    true => u64::from_le_bytes(origin[16 + 8 * index..24 + 8 * index].try_into().ok()?).into(),
                    false => number(origin, 16 + 4 * index).map(u64::from),
                };
                let mut version = format!("{}.{}.{}", part(0)?, part(1)?, part(2)?);
                let start = if wide { 40 } else { 32 };
                for (mark, from) in [('-', start), ('+', start + 16)] {
                    let extra = text(&origin[from..from + 8])?;
                    if !extra.is_empty() {
                        version = format!("{version}{mark}{extra}");
                    }
                }
                *place = Some(graph.add(Npm, &name, &version));
            }
            PROJECT | WORKSPACE => {}
            _ => graph.unknown.push(name),
        }
    }
    for index in 0..rows {
        let (range, origin) = (cell(NEEDS, index)?, cell(ORIGIN, index)?[0]);
        let (from, length) = (number(range, 0)? as usize, number(range, 4)? as usize);
        // Every need has its answer at the same place in the other list. Others share both when they need the same.
        let own = needs.get(from.checked_mul(NEED)?..from.checked_add(length)?.checked_mul(NEED)?)?;
        let answers = cell(ANSWERS, index).and_then(|range| {
            let from = number(range, 0)? as usize;
            answers.get(from.checked_mul(4)?..from.checked_add(length)?.checked_mul(4)?)
        })?;
        for (need, answer) in own.chunks_exact(NEED).zip(answers.chunks_exact(4)) {
            // A need without an answer has a number that no package has.
            let Some(&Some(answer)) = places.get(number(answer, 0)? as usize) else {
                continue;
            };
            let marks = need[16];
            if marks & PEER != 0 && marks & OPTIONAL != 0 {
                continue;
            }
            match places[index] {
                Some(package) if marks & DEV == 0 => graph.needs[package].push(answer),
                None if origin == PROJECT || origin == WORKSPACE => graph.ask(answer, marks & DEV != 0),
                _ => {}
            }
        }
    }
    Some(graph)
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}
