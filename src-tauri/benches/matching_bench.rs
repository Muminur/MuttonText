//! Performance benchmarks for the matching engine.
//!
//! `MatcherEngine::find_match` runs on every key press. Nearly always, nothing
//! matches, so that is the case that has to be fast, whatever the library is like.
//!
//! Every probe is checked once before it is measured: a benchmark for a match that
//! never matches would say nothing.
//!
//! Run with: `cargo bench --bench matching_bench`
//! HTML reports will be generated in `target/criterion/`

use criterion::measurement::WallTime;
use criterion::{
    black_box, criterion_group, criterion_main, BenchmarkGroup, BenchmarkId, Criterion,
};
use muttontext_lib::managers::matching::MatcherEngine;
use muttontext_lib::models::{Combo, ComboBuilder, MatchingMode};

/// The size of a large library.
const LARGE: usize = 5000;

/// Returns keywords with different beginnings and endings, such as "kw0500old".
fn keywords(count: usize) -> impl Iterator<Item = String> {
    let prefixes = [
        "kw", "exp", "snip", "text", "auto", "sig", "addr", "tel", "email", "url",
    ];
    let suffixes = ["", "x", "2", "v2", "new", "old", "temp", "draft", "final"];
    (0..count).map(move |i| {
        let prefix = prefixes[i % prefixes.len()];
        let suffix = suffixes[(i / prefixes.len()) % suffixes.len()];
        format!("{prefix}{i:04}{suffix}")
    })
}

fn combo(keyword: &str, mode: MatchingMode, case_sensitive: bool) -> Combo {
    ComboBuilder::new()
        .keyword(keyword)
        .snippet("Best regards,\nJane Doe\nExample Street 1, 12345 Example City")
        .matching_mode(mode)
        .case_sensitive(case_sensitive)
        .build()
        .expect("Failed to build combo")
}

/// Creates combos of which every fourth is loose and every fifth is case-sensitive.
fn library(count: usize) -> Vec<Combo> {
    keywords(count)
        .enumerate()
        .map(|(i, keyword)| {
            let mode = match i % 4 {
                3 => MatchingMode::Loose,
                _ => MatchingMode::Strict,
            };
            combo(&keyword, mode, i % 5 == 4)
        })
        .collect()
}

fn engine_with(combos: &[Combo]) -> MatcherEngine {
    let mut engine = MatcherEngine::new();
    engine.load_combos(combos);
    engine
}

/// Measures a key press after which the buffer is `buffer`.
fn bench_find(
    group: &mut BenchmarkGroup<WallTime>,
    id: BenchmarkId,
    engine: &MatcherEngine,
    buffer: &str,
    should_match: bool,
) {
    let found = engine.find_match(buffer, None);
    assert_eq!(found.is_some(), should_match, "{buffer:?}");
    group.bench_function(id, |b| {
        b.iter(|| engine.find_match(black_box(buffer), None));
    });
}

/// Measures `find_match` with libraries of different sizes.
fn bench_library_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("library_size");
    for size in [10, 100, 1000, LARGE] {
        let combos = library(size);
        let engine = engine_with(&combos);
        // The combo in the middle, and the same without its first character
        let keyword = combos[size / 2].keyword.as_str();
        let mut bench = |name, buffer: &str, should_match| {
            let id = BenchmarkId::new(name, size);
            bench_find(&mut group, id, &engine, buffer, should_match);
        };
        bench("match", keyword, true);
        bench("almost_a_match", &keyword[1..], false);
        bench("no_match", "international", false);
        // No keyword ends with this character.
        bench("no_candidate", "hej", false);
    }
    group.finish();
}

/// Measures the kinds of combos in a large library.
fn bench_matching_modes(c: &mut Criterion) {
    use MatchingMode::{Loose, Strict};
    let mut group = c.benchmark_group("matching_mode");
    let probe = keywords(LARGE).nth(LARGE / 2).expect("a keyword");
    let in_a_word = format!("x{probe}");
    let after_a_space = format!("hello {probe}");
    for (name, mode, case_sensitive) in [
        ("strict", Strict, false),
        ("strict_case_sensitive", Strict, true),
        ("loose", Loose, false),
        ("loose_case_sensitive", Loose, true),
    ] {
        let combos: Vec<Combo> = keywords(LARGE)
            .map(|keyword| combo(&keyword, mode, case_sensitive))
            .collect();
        let engine = engine_with(&combos);
        let mut bench = |typed, buffer: &str, should_match| {
            let id = BenchmarkId::new(name, typed);
            bench_find(&mut group, id, &engine, buffer, should_match);
        };
        bench("keyword", &probe, true);
        bench("upper_case", &probe.to_uppercase(), !case_sensitive);
        bench("in_a_word", &in_a_word, mode == Loose);
        bench("after_a_space", &after_a_space, true);
    }
    group.finish();
}

/// Measures what happens after every change of the library.
fn bench_engine_loading(c: &mut Criterion) {
    let mut group = c.benchmark_group("engine_loading");
    for size in [100, 1000, LARGE] {
        let combos = library(size);
        group.bench_with_input(
            BenchmarkId::new("load_combos", size),
            &combos,
            |b, combos| {
                b.iter(|| engine_with(black_box(combos)));
            },
        );
    }
    group.finish();
}

criterion_group!(
    benches,
    bench_library_sizes,
    bench_matching_modes,
    bench_engine_loading,
);
criterion_main!(benches);
