use super::*;
use clumsies_bridge::library::{Collection, Query};
use clumsies_memory::{knowledge::Change, record::Fact, world::Entity};

async fn say(l: &Library, project: &str, text: &str) -> Receipt {
    let mut e = input(&Id::new_v4().to_string(), "prompt", Actor::User, text);
    e.project = Some(Entity::project(project));
    l.db.observe(e, SourceAccess::Host, None).await.unwrap()
}

#[tokio::test]
async fn about_me_includes_first_person_facts_but_not_every_project_or_person() {
    let l = Library::open().await;
    let owned = say(&l, "星河", "我开发星河。").await.affected[0];
    say(&l, "星河", "林然维护星河。").await;
    say(&l, "星河", "星河的数据库是 HawDB。").await;
    say(&l, "星河", "以后在这个项目里比较方案，先给我表格。").await;
    let personal = say(&l, "星河", "以后默认用中文回答。").await.affected[0];
    let q = Query {
        collection: Collection::AboutMe,
        ..Default::default()
    };
    let items = l.db.query(q).await.unwrap().items;
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.iter().any(|i| i.id == owned));
    assert!(items.iter().any(|i| i.id == personal));
}

#[tokio::test]
async fn browse_by_alias_separates_subjects_from_where_the_user_spoke() {
    let l = Library::open().await;
    let project = Entity::project("星河").id();
    say(&l, "星河", "这个项目也叫银河").await;
    let unrelated = say(&l, "星河", "以后默认用中文回答。").await.affected[0];
    let receipt = say(&l, "晨光", "星河使用 HawDB。").await;
    let id = receipt.affected[0];
    let detail = l.db.detail(id, 0).await.unwrap();
    assert!(detail.participants.iter().any(|p| p.subject.id == project));
    let matches = l.db.entities("银河".into(), 0).await.unwrap();
    assert_eq!(matches.items.len(), 1, "{matches:?}");
    let found =
        l.db.query(Query {
            collection: Collection::Search,
            text: "银河".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(found.items.iter().any(|it| it.id == id));
    assert!(!found.items.iter().any(|it| it.id == unrelated));
    assert!(matches.items.iter().any(|e| e.id == project), "{matches:?}");
    assert!(
        l.db.entities("晨光".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let page = l.db.entity_memories(project, 0).await.unwrap();
    assert_eq!(page.items.iter().filter(|it| it.id == id).count(), 1);
    let technology = l.db.entities("haw".into(), 0).await.unwrap().items[0].clone();
    assert_eq!(technology.name, "HawDB");
    let ids = l.db.entity_memories(technology.id, 0).await.unwrap();
    assert_eq!(ids.items[0].id, id);
    assert!(
        l.db.entities("%%%".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(l.db.entities("X".repeat(1025), 0).await.is_err());
    let q = Query {
        collection: Collection::Facts,
        ..Default::default()
    };
    assert!(
        l.db.query(q)
            .await
            .unwrap()
            .items
            .iter()
            .any(|it| it.id == id)
    );
    let q = Query {
        collection: Collection::Instructions,
        ..Default::default()
    };
    assert!(
        !l.db
            .query(q)
            .await
            .unwrap()
            .items
            .iter()
            .any(|it| it.id == id)
    );
    let v =
        l.db.change(id, detail.document.version, Change::Revoke)
            .await
            .unwrap();
    assert!(
        l.db.entities("HawDB".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    l.db.delete(id, v).await.unwrap();
    assert!(
        l.db.entity_memories(technology.id, 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
}

#[tokio::test]
async fn graph_search_ranks_exact_and_prefix_matches_before_paginating() {
    let l = Library::open().await;
    for tool in ["AlphaRust", "RustDesk", "Rust"] {
        let entry = say(&l, "星河", &format!("星河使用 {tool}。")).await;
        assert_eq!(entry.affected.len(), 1);
    }
    let mut offset = 0;
    let mut names = Vec::new();
    loop {
        let page =
            l.db.graph_search(Query {
                collection: Collection::Search,
                text: "rust".into(),
                limit: 1,
                offset,
            })
            .await
            .unwrap()
            .names;
        assert_eq!(page.items.len(), 1);
        names.push(page.items[0].name.clone());
        let Some(next) = page.next else { break };
        assert_eq!(next, offset + 1);
        offset = next;
    }
    assert_eq!(names, ["Rust", "RustDesk", "AlphaRust"]);
}

#[tokio::test]
async fn paginate_distinct_names_and_relations_before_reading_memory_bodies() {
    let l = Library::open().await;
    let project = Entity::project("星河").id();
    for n in 0..32 {
        let result = say(&l, "星河", &format!("星河使用 Widget{n:02}。")).await;
        assert_eq!(result.affected.len(), 1);
    }
    let target = clumsies_bridge::library::GraphTarget::Entity { id: project };
    let graph = l.db.graph_neighbors(target, 0).await.unwrap();
    let rest =
        l.db.graph_neighbors(target, graph.next.unwrap())
            .await
            .unwrap();
    assert!(rest.next.is_none());
    assert_eq!(
        graph
            .edges
            .into_iter()
            .chain(rest.edges)
            .map(|edge| edge.memory)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        32
    );
    let search = |offset| Query {
        collection: Collection::Search,
        text: "widget".into(),
        limit: 20,
        offset,
    };
    let first_page = l.db.graph_search(search(0)).await.unwrap();
    let second_page =
        l.db.graph_search(search(first_page.names.next.unwrap()))
            .await
            .unwrap();
    assert!(second_page.names.next.is_none());
    assert_eq!(
        first_page
            .names
            .items
            .into_iter()
            .chain(second_page.names.items)
            .map(|n| n.id)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        32
    );
    let first = l.db.entities("widget".into(), 0).await.unwrap();
    let last =
        l.db.entities("widget".into(), first.next.unwrap())
            .await
            .unwrap();
    assert_eq!(last.next, None);
    let names: std::collections::HashSet<_> = first
        .items
        .into_iter()
        .chain(last.items)
        .map(|n| n.id)
        .collect();
    assert_eq!(names.len(), 32);
    let first = l.db.entity_memories(project, 0).await.unwrap();
    let last =
        l.db.entity_memories(project, first.next.unwrap())
            .await
            .unwrap();
    assert_eq!(last.next, None);
    let memories: std::collections::HashSet<_> = first
        .items
        .into_iter()
        .chain(last.items)
        .map(|m| m.id)
        .collect();
    assert_eq!(memories.len(), 32);
}

#[tokio::test]
async fn correcting_one_relationship_keeps_the_original_offer_until_deleted() {
    use crate::personal::index::Index;
    use clumsies_memory::recall::Request;
    let l = Library::open().await;
    let id = say(&l, "星河", "星河使用 HawDB。").await.affected[0];
    let idx = Index::new(l.db.clone(), l._dir.path().join("cache"));
    let settings = l.db.settings().await.unwrap();
    let req = Request {
        session: "look".into(),
        host: "test".into(),
        request_id: "prompt".into(),
        query: "星河使用什么？".into(),
        project: Some(Entity::project("星河")),
        as_of: None,
        known_at: None,
        target: Some(id),
        goal: None,
        response_to: None,
        historical: false,
        quote: false,
        exclude: vec![],
    };
    let out =
        l.db.recall(&idx, req, settings, std::time::Instant::now())
            .await
            .unwrap();
    let old = out
        .hits
        .iter()
        .find(|h| h.reference.id == id)
        .expect("fact");
    let r = out.record.id;
    assert!(
        l.db.provided(r)
            .await
            .unwrap()
            .iter()
            .all(|x| x.adopted.is_none())
    );
    l.db.adopt("test".into(), "look".into(), r, vec![old.reference])
        .await
        .unwrap();
    let current = l.document(id).await;
    let Fact::Knowledge(k) = current.fact else {
        panic!("knowledge")
    };
    let mut m = k.current().meaning.clone();
    m.statement = "星河使用 Tauri。".into();
    m.title = m.statement.clone();
    m.guidance = m.statement.clone();
    let changed = Entity::named("technology", "Tauri");
    let object = &mut m.claim.as_mut().unwrap().participants[1];
    object.entity = changed.clone();
    let version =
        l.db.change(
            id,
            current.version,
            Change::Correct {
                meaning: Box::new(m),
            },
        )
        .await
        .unwrap();
    assert!(
        l.db.change(id, current.version, Change::Revoke)
            .await
            .is_err()
    );
    let items = l.db.provided(r).await.unwrap();
    let entry = items.iter().find(|x| x.reference == old.reference).unwrap();
    assert!(entry.changed);
    assert_eq!(entry.adopted, Some(true));
    assert_eq!(entry.content.as_ref().unwrap().text, old.text);
    assert!(entry.item.as_ref().unwrap().title.contains("Tauri"));
    assert!(
        l.db.entities("HawDB".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        l.db.entity_memories(l.node(&changed.name).await, 0)
            .await
            .unwrap()
            .items[0]
            .id,
        id
    );
    l.db.delete(id, version).await.unwrap();
    let items = l.db.provided(r).await.unwrap();
    let entry = items.iter().find(|x| x.reference == old.reference).unwrap();
    assert!(entry.content.is_none() && entry.item.is_none());
}

#[tokio::test]
async fn graph_relationships_have_owner_details_and_do_not_survive_revocation() {
    use clumsies_bridge::library::GraphTarget;
    let l = Library::open().await;
    assert!(l.db.graph_overview().await.unwrap().nodes.is_empty());
    let receipt = say(&l, "晨光", "星河的数据库是 HawDB。").await;
    let id = receipt.affected[0];
    let project = l.node("星河").await;
    let technology = l.node("HawDB").await;
    let view = l.db.graph_overview().await.unwrap();
    assert_eq!(view.nodes.len(), 2, "{view:?}");
    assert_eq!(view.edges.len(), 1);
    let edge = &view.edges[0];
    assert_eq!(
        (edge.source, edge.target, edge.memory),
        (project, technology, id)
    );
    assert_eq!(edge.predicate, "database_is");
    let detail = l.db.detail(edge.memory, 0).await.unwrap();
    assert_eq!(detail.observations.items[0].id, receipt.event);
    assert!(detail.recalls.items.is_empty());
    let focus = GraphTarget::Entity { id: technology };
    let neighbors = l.db.graph_neighbors(focus, 0).await.unwrap();
    assert_eq!(neighbors.edges[0].memory, id);
    assert!(
        l.db.graph_neighbors(GraphTarget::Experience { id }, 0)
            .await
            .is_err()
    );
    assert!(
        l.db.graph_neighbors(GraphTarget::Knowledge { id: receipt.event }, 0)
            .await
            .is_err()
    );
    let conversation =
        l.db.graph_neighbors(
            GraphTarget::Experience {
                id: receipt.experience,
            },
            0,
        )
        .await
        .unwrap();
    assert!(conversation.nodes.is_empty() && conversation.edges.is_empty());
    assert!(conversation.next.is_none());
    let source = l.db.detail(receipt.experience, 0).await.unwrap();
    assert!(source.related.items.iter().any(|entry| entry.item.id == id));
    let v =
        l.db.change(id, detail.document.version, Change::Revoke)
            .await
            .unwrap();
    assert!(
        l.db.graph_neighbors(focus, 0)
            .await
            .unwrap()
            .nodes
            .is_empty()
    );
    let overview = l.db.graph_overview().await.unwrap();
    assert!(overview.nodes.is_empty() && overview.edges.is_empty());
    let retired =
        l.db.graph_neighbors(GraphTarget::Knowledge { id }, 0)
            .await
            .unwrap();
    assert!(retired.nodes.is_empty());
    assert!(retired.edges.is_empty());
    l.db.delete(id, v).await.unwrap();
    assert!(
        l.db.graph_neighbors(GraphTarget::Knowledge { id }, 0)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn graph_does_not_present_conversations_or_pending_statements_as_knowledge() {
    use clumsies_bridge::library::GraphTarget;
    use clumsies_memory::knowledge::Validity;
    let l = Library::open().await;
    let question = l
        .event("one", "prompt", Actor::User, "请比较两个方案")
        .await;
    assert!(question.affected.is_empty());
    assert!(l.db.graph_overview().await.unwrap().nodes.is_empty());
    let pending = l
        .event("two", "prompt", Actor::User, "对比方案请列表格")
        .await;
    let id = pending.affected[0];
    let Fact::Knowledge(k) = l.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::Candidate);
    assert!(l.db.graph_overview().await.unwrap().nodes.is_empty());
    let branch =
        l.db.graph_neighbors(GraphTarget::Knowledge { id }, 0)
            .await
            .unwrap();
    assert!(branch.nodes.is_empty() && branch.edges.is_empty());
    assert!(l.db.detail(id, 0).await.is_ok());
}

#[tokio::test]
async fn a_selected_relation_contains_only_its_endpoints() {
    use clumsies_bridge::library::GraphTarget;
    let l = Library::open().await;
    let id = say(&l, "晨光", "星河使用 Tauri。").await.affected[0];
    say(&l, "晨光", "星河使用 React。").await;
    say(&l, "晨光", "晨光使用 Tauri。").await;
    let graph =
        l.db.graph_neighbors(GraphTarget::Knowledge { id }, 0)
            .await
            .unwrap();
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.edges.len(), 1);
    let edge = &graph.edges[0];
    assert_eq!(edge.memory, id);
    assert_eq!(edge.source, l.node("星河").await);
    assert_eq!(edge.target, l.node("Tauri").await);
    let branch =
        l.db.graph_neighbors(GraphTarget::Entity { id: edge.source }, 0)
            .await
            .unwrap();
    assert_eq!(branch.edges.len(), 2);
    assert!(branch.edges.iter().all(|e| e.source == edge.source));
}

#[tokio::test]
async fn graph_search_resolves_alias_and_avoids_exposing_raw_conversation_bodies() {
    use clumsies_bridge::library::GraphTarget;
    let l = Library::open().await;
    let alias = say(&l, "星河", "这个项目也叫银河").await;
    let pref = say(&l, "星河", "以后比较方案先给我表格。").await.affected[0];
    let result =
        l.db.graph_search(Query {
            collection: Collection::Search,
            text: "银河".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(result.names.items.len(), 1);
    assert_eq!(result.names.items[0].name, "星河");
    assert!(
        result
            .results
            .items
            .iter()
            .any(|item| item.id == alias.affected[0])
    );
    assert!(!result.results.items.iter().any(|item| item.id == pref));
    let view = l.db.graph_overview().await.unwrap();
    assert!(
        view.nodes
            .iter()
            .any(|node| node.target == GraphTarget::Knowledge { id: pref })
    );
    assert!(!view.edges.iter().any(|e| e.memory == pref
        && (e.target == result.names.items[0].id || e.source == result.names.items[0].id)));
    let serialized = serde_json::to_string(&view).unwrap();
    assert!(!serialized.contains("observation"));
    assert!(!serialized.contains("这个项目也叫银河"));
    assert!(l.db.detail(pref, 0).await.unwrap().recalls.items.is_empty());
}
