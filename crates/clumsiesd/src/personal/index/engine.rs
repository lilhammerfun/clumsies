//! The search projection has no source payload and can be discarded. Query
//! it against the canonical, persistent HawDB graph at the current epoch.
use super::{Candidate, projection::Node};
use clumsies_memory::{Id, text};
use hawdb::{
    DatabaseReadTransaction, KnowledgeCandidateScoringPolicy, KnowledgeRetrievalRequest,
    ScoreFeature, ScoringSpec, ScoringTerm, SearchDocument, SearchIndex, SearchMode,
};
use std::collections::{BTreeMap, HashMap, HashSet};

pub(super) struct Engine {
    search: SearchIndex,
    versions: HashMap<Id, Id>,
}
impl Engine {
    pub fn new() -> Self {
        Self {
            search: SearchIndex::in_memory(),
            versions: HashMap::new(),
        }
    }
    pub fn apply(&mut self, node: Node, embedding: Option<Vec<f32>>) -> hawdb::Result<()> {
        let id = node.id;
        if node.deleted {
            self.versions.remove(&id);
        } else {
            self.versions.insert(id, node.version);
        }
        if node.content.is_empty() {
            self.search.delete(&format!("memory:{id}"));
        } else {
            self.search.upsert(SearchDocument {
                id: format!("memory:{id}"),
                title: node.title.clone(),
                content: format!("{} {}", node.content, node.tokens()),
                embedding,
                metadata: BTreeMap::from([
                    ("kind".into(), "memory".into()),
                    ("external_id".into(), id.to_string()),
                    ("category".into(), node.kind.to_owned()),
                    ("revision".into(), node.version.to_string()),
                ]),
            })?;
        }
        Ok(())
    }

    pub fn search(
        &mut self,
        db: &DatabaseReadTransaction,
        query: &str,
        vector: Option<Vec<f32>>,
        expand: bool,
    ) -> hawdb::Result<Vec<Candidate>> {
        let limit = if expand { 28 } else { 10 };
        let terms = text::terms(query)
            .into_iter()
            .take(48)
            .collect::<Vec<_>>()
            .join(" ");
        let query_text = if terms.is_empty() {
            text::short(query, 256)
        } else {
            terms
        };
        let result = db.retrieve_knowledge(
            &self.search,
            &KnowledgeRetrievalRequest {
                query_text,
                mode: if vector.is_some() {
                    SearchMode::Hybrid
                } else {
                    SearchMode::Text
                },
                query_embedding: vector,
                limit,
                offset: 0,
                rank_window: Some(limit * 3),
                search_fusion_weights: Default::default(),
                metadata_filters: BTreeMap::new(),
                candidate_limit: Some(limit * 3),
                candidate_scoring: KnowledgeCandidateScoringPolicy::Spec(ScoringSpec {
                    terms: vec![
                        ScoringTerm {
                            weight: 1.,
                            feature: ScoreFeature::SearchScore,
                        },
                        ScoringTerm {
                            weight: 0.18,
                            feature: ScoreFeature::NodeProperty("importance".into()),
                        },
                    ],
                    // Half-life differs per assertion. Apply its time factor once
                    // when scoring verified documents, never on the frozen graph.
                    decay: vec![],
                }),
                graph_seed_limit: if expand { 8 } else { 0 },
                graph_context_limit: if expand { 48 } else { 0 },
                graph_context_max_hops: if expand { 3 } else { 0 },
            },
        )?;
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        let mut add = |key: &str, score: f64, neighbor: bool| {
            let Some(last) = key.rsplit(':').next() else {
                return;
            };
            if let Ok(id) = Id::parse_str(last)
                && let Some(version) = self.versions.get(&id)
                && seen.insert(id)
            {
                found.push(Candidate {
                    id,
                    version: *version,
                    score,
                    neighbor,
                });
            }
        };
        for item in result.candidates {
            add(&item.id, item.score, false);
        }
        if expand {
            for path in result.graph_context_paths {
                for key in [path.source_external_id, path.target_external_id]
                    .into_iter()
                    .flatten()
                {
                    add(&key, 0.5 / (path.hop.max(1) as f64), true);
                }
            }
        }
        Ok(found)
    }
}
