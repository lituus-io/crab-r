// Author: spicyzhug@gmail.com
// Copyright: lituus-io, all rights reserved
//
// Regression (0.5.6): a chain written flat (`a OR b OR ...`, `UNION ALL`,
// joins) is a tree as deep as it is long, and the walks over it recurse.
// A thousand terms overflowed a 2 MiB thread stack: an abort no caller can
// catch. Every statement here is parsed and walked on a 2 MiB thread, the
// stack a spawned thread or an async worker gets.

use crab_r::catalog::{Catalog, CatalogBuilder, ColumnSpec, TableKind, TableSpec};
use crab_r::ir::canon::to_canonical_sql;
use crab_r::ir::fingerprint::{fingerprint, template_fingerprint};
use crab_r::ir::{BindOpts, Binder};
use crab_r::sql::parser::{MAX_HEIGHT_FULL, MAX_HEIGHT_STRICT, TOO_DEEP};
use crab_r::sql::{Mode, Parser};

fn catalog() -> Catalog {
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
}

/// Every chain shape, `n` links long.
fn shapes(n: usize) -> Vec<(&'static str, String)> {
    vec![
        ("or", format!("SELECT a FROM t WHERE a = 0{}", " OR a = 1".repeat(n))),
        ("and", format!("SELECT a FROM t WHERE a = 0{}", " AND a <> 1".repeat(n))),
        ("plus", format!("SELECT a{} AS s FROM t", " + 1".repeat(n))),
        ("concat", format!("SELECT b{} AS s FROM t", " || 'x'".repeat(n))),
        ("union", format!("SELECT a FROM t{}", " UNION ALL SELECT a FROM t".repeat(n))),
        ("join", format!("SELECT 1 FROM t{}", " JOIN t USING (a)".repeat(n))),
        ("comma", format!("SELECT 1 FROM t{}", ", t".repeat(n))),
        ("group", format!("SELECT a{}, COUNT(*) FROM t GROUP BY 1", " + 1".repeat(n))),
    ]
}

/// Parse `sql` and run every walk over it; `Err` is the parse error.
fn walk_all(cat: &Catalog, sql: &str, mode: Mode) -> Result<usize, &'static str> {
    let mut p = Parser::new();
    let parsed = p.parse(sql, mode).map_err(|e| e.msg)?;
    let mut b = Binder::new();
    let opts = BindOpts { default_project: "p", default_dataset: Some("d"), mode: Mode::Full };
    let bound = b.bind(&parsed, cat, opts);
    let lineage = crab_r::ir::lineage(&parsed, bound, cat);
    let _ = crab_r::ir::lineage::conditions(&parsed, bound, cat);
    let _ = fingerprint(&parsed, bound, cat);
    let _ = template_fingerprint(&parsed, bound, cat);
    let canon = to_canonical_sql(&parsed, bound, cat);
    let plain = crab_r::sql::emit::to_sql(&parsed);
    assert!(!canon.is_empty() && !plain.is_empty());
    let reads = crab_r::sql::referenced_tables(sql, None).map_err(|e| e.msg)?;
    assert!(!reads.is_empty());
    Ok(lineage.len())
}

fn on_small_stack<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> R {
    std::thread::Builder::new().stack_size(2 << 20).spawn(f).unwrap().join().unwrap()
}

#[test]
fn long_chains_are_walked_without_overflowing() {
    on_small_stack(|| {
        let cat = catalog();
        // Well past where 0.5.5 overflowed (600 in an unoptimised build,
        // 2,000 in an optimised one), and under the limit.
        for n in [1, 64, 200, 600, 2_000, 3_500] {
            for (shape, sql) in shapes(n) {
                assert!(walk_all(&cat, &sql, Mode::Full).is_ok(), "{shape} of {n}");
            }
        }
    });
}

#[test]
fn a_chain_past_the_limit_is_a_parse_error() {
    on_small_stack(|| {
        let cat = catalog();
        for n in [MAX_HEIGHT_FULL as usize + 1, 20_000, 200_000] {
            for (shape, sql) in shapes(n) {
                assert_eq!(walk_all(&cat, &sql, Mode::Full), Err(TOO_DEEP), "{shape} of {n}");
            }
        }
        // Model-written SQL has the lower limit.
        let n = MAX_HEIGHT_STRICT as usize + 1;
        let sql = format!("SELECT a FROM t WHERE a = 0{}", " OR a = 1".repeat(n));
        assert_eq!(walk_all(&cat, &sql, Mode::Strict), Err(TOO_DEEP));
        assert!(walk_all(&cat, &sql, Mode::Full).is_ok());
    });
}

#[test]
fn chains_inside_chains_add_up() {
    on_small_stack(|| {
        let cat = catalog();
        let chain = |n: usize| format!("a{}", " + 1".repeat(n));
        // An operand that is itself a chain: the path runs through both.
        let nested = |outer: usize, inner: usize| {
            format!("SELECT ({}){} AS s FROM t", chain(inner), " + 1".repeat(outer))
        };
        assert!(walk_all(&cat, &nested(1_500, 1_500), Mode::Full).is_ok());
        assert_eq!(walk_all(&cat, &nested(3_000, 3_000), Mode::Full), Err(TOO_DEEP));
        // A chain per set operand, per subquery, per select item.
        let sql = format!(
            "SELECT {c} AS s FROM t WHERE a IN (SELECT {c} FROM t{u}){u}",
            c = chain(900),
            u = " UNION ALL SELECT a FROM t".repeat(900)
        );
        assert!(walk_all(&cat, &sql, Mode::Full).is_ok());
        // Many short chains side by side are not a tall tree.
        let wide = format!("SELECT {} FROM t", vec!["a + 1 + 2 AS x"; 20_000].join(", "));
        assert_eq!(walk_all(&cat, &wide, Mode::Full), Ok(20_000));
    });
}

#[test]
fn a_script_keeps_the_height_of_its_tallest_statement() {
    let mut p = Parser::new();
    let tall = format!("SELECT a FROM t WHERE a = 0{}", " OR a = 1".repeat(700));
    let text = format!("SELECT 1; {tall}; SELECT 2");
    let script = p.parse_script(&text, Mode::Full).unwrap();
    assert!((700..800).contains(&script.ast.height()), "{}", script.ast.height());
    let short = p.parse("SELECT a + 1 FROM t", Mode::Full).unwrap();
    assert!(short.ast.height() < 16, "reset with each parse: {}", short.ast.height());
}
