// Author: spicyzhug@gmail.com
// Copyright: lituus-io, all rights reserved
//
// Long flat chains (`a OR b OR ...`, `UNION ALL`, joins): a tree as deep as
// it is long. Every walk over one must stay linear in its length; the cost
// here is per statement, parse to canonical SQL, at 250 and at 2,000 links
// (eight times the links: eight times the time, not sixty-four).

use crab_r::catalog::{Catalog, CatalogBuilder, ColumnSpec, TableKind, TableSpec};
use crab_r::ir::canon::to_canonical_sql;
use crab_r::ir::fingerprint::fingerprint;
use crab_r::ir::{BindOpts, Binder};
use crab_r::sql::{Mode, Parser};
use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use std::hint::black_box;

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

fn shapes(n: usize) -> [(&'static str, String); 5] {
    [
        ("or", format!("SELECT a FROM t WHERE a = 0{}", " OR a = 1".repeat(n))),
        ("plus", format!("SELECT a{} AS s FROM t", " + 1".repeat(n))),
        ("union", format!("SELECT a FROM t{}", " UNION ALL SELECT a FROM t".repeat(n))),
        ("join", format!("SELECT 1 FROM t{}", " JOIN t USING (a)".repeat(n))),
        ("group", format!("SELECT a{}, COUNT(*) FROM t GROUP BY 1", " + 1".repeat(n))),
    ]
}

fn bench(c: &mut Criterion) {
    let cat = catalog();
    let opts = BindOpts { default_project: "p", default_dataset: Some("d"), mode: Mode::Full };
    let mut g = c.benchmark_group("tall");
    g.sample_size(20);
    for n in [250usize, 2_000] {
        for (shape, sql) in shapes(n) {
            g.throughput(Throughput::Elements(n as u64));
            g.bench_with_input(BenchmarkId::new(shape, n), &sql, |b, sql| {
                let mut p = Parser::new();
                let mut binder = Binder::new();
                b.iter(|| {
                    let parsed = p.parse(black_box(sql), Mode::Full).unwrap();
                    let bound = binder.bind(&parsed, &cat, opts);
                    let fp = fingerprint(&parsed, bound, &cat);
                    let lineage = crab_r::ir::lineage(&parsed, bound, &cat).len();
                    (fp, lineage, to_canonical_sql(&parsed, bound, &cat).len())
                });
            });
        }
    }
    g.finish();
}

criterion_group!(benches, bench);
criterion_main!(benches);
