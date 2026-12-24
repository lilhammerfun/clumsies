use super::*;
use clumsies_bridge::library::{FieldValue, GraphTarget, NodeProfile};
use clumsies_memory::{knowledge::Change, record::Fact};

async fn profile(l: &Library) -> NodeProfile {
    let id = l.node("Tauri").await;
    let view =
        l.db.graph_neighbors(GraphTarget::Entity { id }, 0)
            .await
            .unwrap();
    let profile = view.profile.unwrap();
    assert_eq!(profile.id, id);
    profile
}

#[tokio::test]
async fn an_unrelated_statement_in_the_same_message_does_not_erase_a_mention() {
    let l = Library::open().await;
    let edge = l
        .event("one", "1", Actor::User, "Glimpse 使用 Tauri。")
        .await
        .affected[0];
    let mixed = l
        .event("two", "1", Actor::User, "提到了 Tauri。Atlas 使用 Rust。")
        .await;
    assert_eq!(mixed.affected.len(), 1);
    let Fact::Observation(o) = l.document(mixed.event).await.fact else {
        panic!()
    };
    assert!(o.mentions.iter().any(|e| e.name == "Tauri"));
    assert_eq!(profile(&l).await.state.unwrap().observations, 2);
    assert_eq!(
        l.db.detail(edge, 0)
            .await
            .unwrap()
            .state
            .unwrap()
            .observations,
        1
    );
}

#[tokio::test]
async fn familiarity_does_not_reinforce_an_unrelated_edge() {
    let l = Library::open().await;
    let mut event = input("old", "1", Actor::User, "Glimpse 使用 Tauri。");
    let at = crate::personal::now() - 86400000 * 14;
    event.occurred_at = Some(at);
    let first = l.db.observe(event, SourceAccess::Host, None).await.unwrap();
    let id = first.affected[0];
    let before = l.db.detail(id, 0).await.unwrap().state.unwrap();
    assert_eq!(before.first_observed_at, Some(at));
    assert_eq!(before.observations, 1);
    assert!(before.strength < 0.25, "{before:?}");
    let second = l.event("two", "1", Actor::User, "Atlas 使用 Tauri。").await;
    let mut more = input("two", "2", Actor::User, "Clumsies 使用 Tauri。");
    more.experience = Some(second.experience);
    l.db.observe(more, SourceAccess::Host, None).await.unwrap();
    l.event("three", "1", Actor::User, "Stream 使用 Tauri。")
        .await;
    let node = profile(&l).await.state.unwrap();
    let edge = l.db.detail(id, 0).await.unwrap().state.unwrap();
    assert_eq!(node.observations, 3);
    assert_eq!(node.first_observed_at, Some(at));
    assert_eq!(edge.observations, 1);
    assert_eq!(edge.last_observed_at, Some(at));
    assert!(node.strength > edge.strength, "{node:?} {edge:?}");
    assert_eq!(before.half_life_days, edge.half_life_days);
    assert!(node.half_life_days > edge.half_life_days);
    assert_eq!(node.last_recalled_at, None);
    let q = world::question(None, "Glimpse 使用什么技术？");
    let out = world::find(&l, q).await;
    assert!(out.hits.iter().any(|h| h.reference.id == id), "{out:?}");
    let recalled = l.db.detail(id, 0).await.unwrap().state.unwrap();
    assert!(recalled.last_recalled_at.is_some());
    let node2 = profile(&l).await.state.unwrap();
    assert_eq!(node2.last_recalled_at, recalled.last_recalled_at);
    assert_eq!(node2.observations, node.observations);
    assert_eq!(node2.half_life_days, node.half_life_days);
}

#[tokio::test]
async fn node_fields_have_independent_sources_corrections_and_revocation() {
    let l = Library::open().await;
    let edge = l
        .event("one", "1", Actor::User, "Glimpse 使用 Tauri。")
        .await
        .affected[0];
    let label = l
        .event("two", "1", Actor::User, "Tauri 的标签是 桌面框架。")
        .await;
    let property = l
        .event("three", "1", Actor::User, "Tauri 的许可证是 MIT。")
        .await;
    let alias = l.event("four", "1", Actor::User, "Tauri 也叫 小星。").await;
    let p = profile(&l).await;
    let overview = l.db.graph_overview().await.unwrap();
    assert!(
        !overview
            .nodes
            .iter()
            .any(|n| n.category == "alias" || n.label.contains("许可证"))
    );
    assert_eq!(p.fields.len(), 3, "{p:?}");
    for field in &p.fields {
        let selected =
            l.db.graph_neighbors(GraphTarget::Knowledge { id: field.memory }, 0)
                .await
                .unwrap();
        assert_eq!(selected.nodes.len(), 1);
        assert_eq!(selected.nodes[0].target, GraphTarget::Entity { id: p.id });
        assert!(selected.edges.is_empty());
        let profile = selected.profile.unwrap();
        assert_eq!(profile.id, p.id);
        assert_eq!(profile.fields.len(), 1);
        assert_eq!(profile.fields[0].memory, field.memory);
    }
    let id = property.affected[0];
    assert!(p.fields.iter().any(|f| f.memory == label.affected[0]
        && matches!(&f.value,FieldValue::Label{value} if value=="桌面框架")));
    assert!(p.fields.iter().any(|f| f.memory == alias.affected[0]
        && matches!(&f.value,FieldValue::Alias{value} if value=="小星")));
    assert!(p.fields.iter().any(|f| f.memory == id
        && matches!(&f.value,FieldValue::Property{name,value} if name=="许可证" && value=="MIT")));
    let q = world::question(None, "Tauri 的许可证是什么？");
    let offered = world::find(&l, q).await;
    assert!(
        offered.hits.iter().any(|h| h.reference.id == id),
        "{offered:?}"
    );
    let detail = l.db.detail(id, 0).await.unwrap();
    assert!(detail.state.unwrap().last_recalled_at.is_some());
    assert_eq!(detail.observations.items[0].id, property.event);
    let Fact::Knowledge(k) = detail.document.fact else {
        panic!()
    };
    let mut meaning = k.current().meaning.clone();
    meaning.statement = "Tauri 的许可证是 Apache-2.0".into();
    let version =
        l.db.change(
            id,
            detail.document.version,
            Change::Correct {
                meaning: Box::new(meaning),
            },
        )
        .await
        .unwrap();
    let revised = profile(&l).await;
    assert!(
        revised.fields.iter().any(|f| f.memory == id
            && matches!(&f.value,FieldValue::Property{value,..} if value=="Apache-2.0")),
        "{revised:?}"
    );
    let detail = l.db.detail(id, 0).await.unwrap();
    assert_eq!(detail.observations.items[0].id, property.event);
    let state = detail.state.unwrap();
    assert_eq!(state.observations, 0);
    assert_eq!(state.last_recalled_at, None);
    l.db.change(id, version, Change::Revoke).await.unwrap();
    let p = profile(&l).await;
    assert_eq!(p.fields.len(), 2);
    assert!(p.fields.iter().all(|f| f.memory != id));
    assert_eq!(
        l.db.detail(edge, 0)
            .await
            .unwrap()
            .state
            .unwrap()
            .observations,
        1
    );
    l.db.delete(label.experience, l.document(label.experience).await.version)
        .await
        .unwrap();
    assert!(
        profile(&l)
            .await
            .fields
            .iter()
            .all(|field| field.memory != label.affected[0])
    );
}

#[tokio::test]
async fn a_declaration_can_introduce_a_node_but_a_question_cannot_label_it() {
    let l = Library::open().await;
    let first = l
        .event(
            "one",
            "1",
            Actor::User,
            "Glimpse 使用 Tauri。Tauri 的标签是桌面框架。",
        )
        .await;
    assert_eq!(first.affected.len(), 2);
    l.event(
        "two",
        "2",
        Actor::User,
        "Tauri 的标签是什么。Tauri 的许可证可能是 MIT。",
    )
    .await;
    let p = profile(&l).await;
    assert_eq!(p.fields.len(), 1);
    assert_eq!(
        l.db.detail(first.affected[0], 0)
            .await
            .unwrap()
            .state
            .unwrap()
            .observations,
        1
    );
}

#[tokio::test]
async fn familiar_objects_keep_their_ranking_signal_after_the_window_is_full() {
    use crate::personal::analysis::Services;
    let l = Library::open().await;
    let service = Services::default();
    let start = crate::personal::now() - 100_000;
    let mut count = 0;
    for end in [64, 65, 96] {
        while count < end {
            let mut page = vec![];
            while count < end && page.len() < clumsies_bridge::session::PAGE_EVENTS {
                count += 1;
                let mut event = input(
                    &format!("session{count}"),
                    "1",
                    Actor::User,
                    &format!("App{count} 使用 Tauri。"),
                );
                event.occurred_at = Some(start + count * 1000);
                page.push(event);
            }
            service.import(&l.db, page).await.unwrap();
        }
        let id = l.node("Tauri").await;
        let signal =
            l.db.read(move |tx| store::attention::familiarity(tx, id, start + 100_000))
                .await
                .unwrap();
        assert!(signal > 0.9, "{end} observations: {signal}");
        let state = profile(&l).await.state.unwrap();
        assert_eq!(state.observations, end as usize);
        assert_eq!(state.first_observed_at, Some(start + 1000));
        assert_eq!(state.last_observed_at, Some(start + end * 1000));
    }
}
