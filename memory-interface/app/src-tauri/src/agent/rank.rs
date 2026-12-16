//! C.1、C.3，候选与检索都按同一套字词权重排序。
use super::rules::{normalize, tokens};
use std::collections::{BTreeSet, HashMap};

pub(crate) struct Document<T> {
    pub value: T,
    pub text: String,
    pub priority: (bool, bool),
    pub boost: f64,
}

impl<T> Document<T> {
    pub fn new(value: T, text: String) -> Self {
        Self {
            value,
            text,
            priority: (false, false),
            boost: 1.,
        }
    }
}

pub(crate) fn rank<T>(
    docs: Vec<Document<T>>,
    queries: &[String],
    limit: usize,
    candidates: bool,
) -> Vec<T> {
    let query: Vec<_> = queries
        .iter()
        .map(|q| (normalize(q).to_lowercase(), tokens(q)))
        .collect();
    let terms: BTreeSet<_> = query.iter().flat_map(|(_, terms)| terms).collect();
    let mut freq = HashMap::new();
    let docs: Vec<_> = docs
        .into_iter()
        .map(|doc| {
            let ts = tokens(&doc.text);
            for term in &terms {
                if ts.contains(*term) {
                    *freq.entry(*term).or_insert(0) += 1;
                }
            }
            (doc, ts)
        })
        .collect();
    let n = docs.len() as f64;
    let mut scores: Vec<_> = docs
        .into_iter()
        .filter_map(|(doc, ts)| {
            let text = normalize(&doc.text).to_lowercase();
            let score = query
                .iter()
                .map(|(q, words)| {
                    let lexical = words
                        .intersection(&ts)
                        .map(|w| 1. + ((n + 1.) / (1. + freq[w] as f64)).ln())
                        .sum::<f64>();
                    lexical
                        + if !q.is_empty() && text.contains(q) {
                            3.
                        } else {
                            0.
                        }
                })
                .fold(if query.is_empty() { 1. } else { 0. }, f64::max);
            (score > 0.).then_some((doc.priority, score * doc.boost, doc.value))
        })
        .collect();
    scores.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.total_cmp(&a.1)));
    let cutoff = if candidates {
        scores.first().map_or(0., |d| d.1 * 0.4)
    } else {
        0.
    };
    scores
        .into_iter()
        .filter(|(_, score, _)| *score >= cutoff)
        .take(limit)
        .map(|(_, _, v)| v)
        .collect()
}
