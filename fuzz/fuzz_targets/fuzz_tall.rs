// Author: spicyzhug@gmail.com
// Copyright: lituus-io, all rights reserved
//
// Long and nested chains through every walk over a statement. A chain
// written flat (`a OR b OR ...`, `UNION ALL`, joins) is a tree as deep as
// it is long; the bytes choose the shapes, how long each is and how they
// nest. Whatever they build is either refused by the parser (too deep) or
// parsed and walked: bound, fingerprinted, traced and emitted, and what is
// emitted parses again. Never a stack overflow, which no assertion catches.

#![no_main]

use crab_r::catalog::{Catalog, CatalogBuilder, ColumnSpec, TableKind, TableSpec};
use crab_r::ir::canon::to_canonical_sql;
use crab_r::ir::fingerprint::fingerprint;
use crab_r::ir::{BindOpts, Binder};
use crab_r::sql::emit::to_sql;
use crab_r::sql::parser::{TOO_COMPLEX, TOO_DEEP};
use crab_r::sql::{Mode, Parser};
use libfuzzer_sys::fuzz_target;
use std::sync::OnceLock;

fn catalog() -> &'static Catalog {
    static C: OnceLock<Catalog> = OnceLock::new();
    C.get_or_init(|| {
        let col = |p: &str, t: &str, o: u32| ColumnSpec {
            path: p.into(),
            data_type: t.into(),
            ordinal: o,
            nullable: true,
            partitioning: false,
            hidden: false,
            clustering: None,
            description: None,
        };
        let mut b = CatalogBuilder::new("p");
        b.add_table(TableSpec {
            dataset: "d".into(),
            name: "t".into(),
            kind: TableKind::Table,
            description: None,
            row_count: 0,
            logical_bytes: 0,
            last_modified_ms: 0,
            require_partition_filter: false,
            columns: vec![col("a", "INT64", 1), col("b", "STRING", 2)],
        });
        Catalog::from_bytes(objstore_r::Bytes::from(b.build(1, 0).unwrap())).unwrap()
    })
}

/// An expression: a chain of `n` links, whose operand is `inner`.
fn expr(kind: u8, n: usize, inner: &str) -> String {
    let link = match kind % 6 {
        0 => " + 1",
        1 => " OR a = 1",
        2 => " AND a <> 2",
        3 => " || 'x'",
        4 => " - a",
        _ => " = a",
    };
    // A comparison chain does not associate: one link only.
    let n = if kind % 6 == 5 { n.min(1) } else { n };
    format!("({inner}){}", link.repeat(n))
}

fuzz_target!(|data: &[u8]| {
    // Three bytes a level: a shape, and a length of up to 6,000 links.
    let mut e = String::from("a");
    let mut from = String::from("t");
    let mut tail = String::new();
    for step in data.chunks_exact(3).take(6) {
        let n = usize::from(u16::from_le_bytes([step[1], step[2]])) % 6_000;
        match step[0] % 10 {
            0..=5 => e = expr(step[0] % 10, n, &e),
            6 => from.push_str(&", t".repeat(n)),
            7 => from.push_str(&" JOIN t USING (a)".repeat(n)),
            8 => tail.push_str(&" UNION ALL SELECT a FROM t".repeat(n)),
            _ => e = format!("(SELECT {e} FROM t LIMIT 1)"),
        }
    }
    let sql = format!("SELECT {e} AS x FROM {from}{tail}");
    let cat = catalog();
    let mut p = Parser::new();
    let parsed = match p.parse(&sql, Mode::Full) {
        Ok(parsed) => parsed,
        Err(e) => {
            assert!(e.msg == TOO_DEEP || e.msg == TOO_COMPLEX, "{}: {}", e.msg, &sql[..sql.len().min(200)]);
            return;
        }
    };
    let mut b = Binder::new();
    let opts = BindOpts { default_project: "p", default_dataset: Some("d"), mode: Mode::Full };
    let bound = b.bind(&parsed, cat, opts);
    let _ = fingerprint(&parsed, bound, cat);
    let _ = crab_r::ir::lineage(&parsed, bound, cat);
    let _ = crab_r::ir::lineage::conditions(&parsed, bound, cat);
    let canon = to_canonical_sql(&parsed, bound, cat);
    let plain = to_sql(&parsed);
    let _ = crab_r::sql::referenced_tables(&sql, None);
    // What is written parses again, unless writing it took it past a limit.
    for text in [canon, plain] {
        if let Err(e) = Parser::new().parse(&text, Mode::Full) {
            assert!(e.msg == TOO_DEEP || e.msg == TOO_COMPLEX, "emitted SQL does not parse: {}", e.msg);
        }
    }
});
