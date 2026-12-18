use super::*;
use clumsies_bridge::api::{IdentityAction, IdentityEdit, StatementVersion};
use clumsies_memory::{
    RuleError,
    knowledge::{Knowledge, Relation, Validity},
    record::Fact,
    world::Entity,
};

async fn knowledge(l: &Library, id: Id) -> Knowledge {
    let Fact::Knowledge(k) = l.document(id).await.fact else {
        panic!("expected knowledge")
    };
    k
}

async fn version(l: &Library, id: Id) -> StatementVersion {
    StatementVersion {
        id,
        version: l.document(id).await.version,
    }
}

async fn subject(l: &Library, id: Id) -> Entity {
    knowledge(l, id)
        .await
        .current()
        .meaning
        .claim
        .as_ref()
        .unwrap()
        .participants[0]
        .entity
        .clone()
}

#[tokio::test]
async fn two_people_are_distinguished_in_the_next_session_without_rewriting_sources() {
    let l = Library::open().await;
    let a = l
        .event("talk", "1", Actor::User, "林然负责维护 Clumsies。")
        .await;
    let b = l
        .event("talk", "2", Actor::User, "林然还负责维护 Glimpse。")
        .await;
    let first = a.affected[0];
    let second = b.affected[0];
    let initial = l.node("林然").await;
    assert_eq!(subject(&l, first).await.id(), initial);
    assert_eq!(subject(&l, second).await.id(), initial);
    let original = l.document(b.event).await;
    let before = knowledge(&l, second).await;
    assert_eq!(
        before.current().meaning.claim.as_ref().unwrap().predicate,
        "maintains"
    );
    let correction = "等等，这两个林然不是同一个人。";
    let c = l.event("talk", "3", Actor::User, correction).await;
    assert_eq!(c.affected, [second]);
    assert_eq!(original, l.document(b.event).await);
    let updated = knowledge(&l, second).await;
    let revised = subject(&l, second).await.id();
    assert_ne!(initial, revised);
    assert_eq!(updated.history().len(), 1);
    assert_eq!(
        updated.current().time().valid_at,
        before.current().time().valid_at
    );
    assert_eq!(
        updated.current().meaning.statement,
        before.current().meaning.statement
    );
    assert_eq!(updated.current().evidence.len(), 2);
    assert_eq!(updated.current().evidence[0].observation, b.event);
    assert_eq!(updated.current().evidence[1].observation, c.event);
    assert_eq!(updated.current().evidence[1].relation, Relation::Qualifies);
    assert_eq!(updated.support_count(), 1);
    for person in [initial, revised] {
        let state =
            l.db.read(move |tx| store::attention::node_state(tx, person))
                .await
                .unwrap()
                .unwrap();
        assert_eq!(state.observations, 1, "a split must not credit both people");
    }
    assert_eq!(
        l.db.entities("林然".into(), 0).await.unwrap().items.len(),
        2
    );
    assert_eq!(
        l.db.entity_memories(initial, 0).await.unwrap().items[0].id,
        first
    );
    assert_eq!(
        l.db.entity_memories(revised, 0).await.unwrap().items[0].id,
        second
    );
    assert!(
        l.event("talk", "3", Actor::User, correction)
            .await
            .duplicate
    );
    for (project, wanted, excluded) in [("Clumsies", first, second), ("Glimpse", second, first)] {
        let reply = world::find(
            &l,
            world::question(None, &format!("谁负责维护 {project}？")),
        )
        .await;
        assert!(
            reply.hits.iter().any(|h| h.reference.id == wanted),
            "{reply:?}"
        );
        assert!(!reply.hits.iter().any(|h| h.reference.id == excluded));
        if wanted == second {
            assert!(
                reply.hits.iter().any(|h| h.text.contains("同名者")),
                "{reply:?}"
            );
        }
    }
    let uncertain = l
        .event("followup", "1", Actor::User, "林然开发 Atlas。")
        .await;
    assert!(uncertain.affected.is_empty());
    assert!(matches!(
        l.document(uncertain.event).await.fact,
        Fact::Observation(_)
    ));
    assert!(
        l.db.entities("Atlas".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    let clarified = l
        .event(
            "followup",
            "2",
            Actor::User,
            "我指的是维护 Glimpse 的林然。",
        )
        .await;
    assert_eq!(clarified.affected.len(), 1, "{clarified:?}");
    let resolved = knowledge(&l, clarified.affected[0]).await;
    assert_eq!(
        resolved.current().meaning.claim.as_ref().unwrap().predicate,
        "develops"
    );
    assert_eq!(subject(&l, clarified.affected[0]).await.id(), revised);
    assert_eq!(resolved.current().evidence[0].observation, uncertain.event);
    assert_eq!(resolved.current().identified_by, Some(clarified.event));
    assert_eq!(resolved.support_count(), 1);
    assert!(
        l.event(
            "followup",
            "2",
            Actor::User,
            "我指的是维护 Glimpse 的林然。"
        )
        .await
        .duplicate
    );
    let again = l
        .event("other", "1", Actor::User, "Glimpse 由林然负责维护。")
        .await;
    assert_eq!(again.affected, [second]);
    assert_eq!(knowledge(&l, second).await.support_count(), 2);
    assert_eq!(subject(&l, second).await.id(), revised);
}

#[tokio::test]
async fn singular_pronouns_use_only_a_unique_subject_from_the_immediately_preceding_user_turn() {
    let l = Library::open().await;
    let a = l.event("story", "1", Actor::User, "苏蕾维护 Atlas。").await;
    l.event("story", "2", Actor::Assistant, "我建议由周林维护 Glimpse。")
        .await;
    let b = l
        .event("story", "3", Actor::User, "她还维护 Glimpse。")
        .await;
    assert_eq!(b.affected.len(), 1);
    assert_eq!(subject(&l, b.affected[0]).await.id(), l.node("苏蕾").await);
    let k = knowledge(&l, b.affected[0]).await;
    assert_eq!(k.current().identified_by, Some(a.event));
    assert_eq!(k.current().evidence[0].observation, b.event);
    assert!(
        l.event("new", "1", Actor::User, "她还维护 Stream。")
            .await
            .affected
            .is_empty()
    );
    l.db.delete(a.experience, l.document(a.experience).await.version)
        .await
        .unwrap();
    let k = knowledge(&l, b.affected[0]).await;
    assert_eq!(k.current().validity, Validity::NeedsClarification);
    assert!(k.current().identified_by.is_none());
}

#[tokio::test]
async fn a_condition_is_not_a_project_name_or_a_universal_technology_choice() {
    let l = Library::open().await;
    let receipt = l
        .event("a", "1", Actor::User, "Glimpse 只在测试环境使用 SQLite。")
        .await;
    let fact = receipt.affected[0];
    let k = knowledge(&l, fact).await;
    let meaning = &k.current().meaning;
    assert_eq!(
        meaning.claim.as_ref().unwrap().participants[0].entity.name,
        "Glimpse"
    );
    assert!(
        l.db.entities("测试环境".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(meaning.applicable("Glimpse 测试环境使用什么？"));
    for (query, present) in [
        ("Glimpse 测试环境使用什么技术？", true),
        ("Glimpse 生产环境使用什么技术？", false),
        ("Glimpse 使用什么技术？", false),
    ] {
        let found = world::find(&l, world::question(None, query)).await;
        assert_eq!(
            found.hits.iter().any(|h| h.reference.id == fact),
            present,
            "{query} {found:?}"
        );
    }
}

#[tokio::test]
async fn a_pair_needs_exactly_two_referents_in_one_session_and_the_users_own_words() {
    let l = Library::open().await;
    l.event("s", "1", Actor::User, "林然维护 Clumsies。").await;
    l.event("s", "2", Actor::User, "林然维护 Glimpse。").await;
    for (session, id, actor, text) in [
        ("other", "3", Actor::User, "这两个林然不是同一个人。"),
        ("s", "4", Actor::Assistant, "这两个林然不是同一个人。"),
        ("s", "5", Actor::User, "这两个林然不是同一个人吗？"),
        ("s", "6", Actor::User, "“这两个林然不是同一个人。”"),
    ] {
        assert!(l.event(session, id, actor, text).await.affected.is_empty());
    }
    l.event("s", "7", Actor::User, "林然开发 Atlas。").await;
    assert!(
        l.event("s", "8", Actor::User, "这两个林然不是同一个人。")
            .await
            .affected
            .is_empty()
    );
    l.node("林然").await;
}

#[tokio::test]
async fn rename_and_reclassification_keep_ids_and_stale_multi_edits_are_atomic() {
    let l = Library::open().await;
    let a = l
        .event("a", "1", Actor::User, "Clumsies 使用 Tauri。")
        .await;
    let b = l.event("b", "2", Actor::User, "Glimpse 使用 Tauri。").await;
    let c = l.event("c", "3", Actor::User, "Tauri 是桌面框架。").await;
    let d = l.event("d", "4", Actor::User, "Tauri 也叫 小星。").await;
    assert_eq!(
        l.count("SELECT count(*) AS n FROM entity_names WHERE entity_kind='alias'")
            .await,
        0
    );
    let id = l.node("Tauri").await;
    let mut statements = vec![];
    for source in [&a, &b, &c, &d] {
        statements.push(version(&l, source.affected[0]).await);
    }
    let edit = IdentityEdit {
        from: id,
        action: IdentityAction::Rename {
            name: "Star".into(),
            kind: Some("framework".into()),
        },
        statements,
    };
    let mut stale = edit.clone();
    stale.statements[2].version = Id::new_v4();
    assert!(matches!(
        l.db.resolve_identity(stale).await,
        Err(Error::Rule(RuleError::StaleRevision))
    ));
    assert_eq!(
        l.document(a.affected[0]).await.version,
        edit.statements[0].version
    );
    let result = l.db.resolve_identity(edit).await.unwrap();
    assert_eq!(result.node, id);
    for name in ["Star", "Tauri", "小星"] {
        let found = l.db.entities(name.into(), 0).await.unwrap().items;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].id, id);
        assert_eq!(found[0].kind, "framework");
        assert_eq!(found[0].name, "Star");
    }
    let again = l.event("d", "5", Actor::User, "Glimpse 使用 小星。").await;
    assert_eq!(again.affected, b.affected);
    let k = knowledge(&l, b.affected[0]).await;
    assert_eq!(k.support_count(), 2);
    assert_eq!(k.current().validity, Validity::Active);
    assert_eq!(k.current().evidence[0].observation, b.event);
    assert_eq!(k.history()[0].participant(id).unwrap().name, "Tauri");
}

#[tokio::test]
async fn undo_cannot_restore_an_outdated_name_to_a_live_node() {
    let l = Library::open().await;
    let first = l
        .event("s", "a", Actor::User, "林然维护 Clumsies。")
        .await
        .affected[0];
    let second = l
        .event("s", "b", Actor::User, "林然维护 Glimpse。")
        .await
        .affected[0];
    let original = l.node("林然").await;
    let split =
        l.db.resolve_identity(IdentityEdit {
            from: original,
            action: IdentityAction::Split,
            statements: vec![version(&l, second).await],
        })
        .await
        .unwrap();
    l.db.resolve_identity(IdentityEdit {
        from: original,
        action: IdentityAction::Rename {
            name: "林冉".into(),
            kind: None,
        },
        statements: vec![version(&l, first).await],
    })
    .await
    .unwrap();
    let stale =
        l.db.resolve_identity(IdentityEdit {
            from: split.node,
            action: IdentityAction::Undo,
            statements: split.statements.clone(),
        })
        .await;
    assert!(matches!(stale, Err(Error::Rule(RuleError::StaleRevision))));
    assert_eq!(subject(&l, second).await.id(), split.node);
    assert_eq!(subject(&l, first).await.name, "林冉");
    // A fresh merge targets the current identity and keeps its corrected name.
    l.db.resolve_identity(IdentityEdit {
        from: split.node,
        action: IdentityAction::Merge { into: original },
        statements: split.statements,
    })
    .await
    .unwrap();
    let merged = subject(&l, second).await;
    assert_eq!((merged.id(), merged.name.as_str()), (original, "林冉"));
}

#[tokio::test]
async fn duplicate_objects_can_be_joined_and_restored_by_reference() {
    let l = Library::open().await;
    l.event("a", "1", Actor::User, "林然维护 Clumsies。").await;
    let edge = l
        .event("b", "1", Actor::User, "Lin维护 Glimpse。")
        .await
        .affected[0];
    let into = l.node("林然").await;
    let from = l.node("Lin").await;
    let result =
        l.db.resolve_identity(IdentityEdit {
            from,
            action: IdentityAction::Merge { into },
            statements: vec![version(&l, edge).await],
        })
        .await
        .unwrap();
    assert_eq!(result.node, into);
    assert_eq!(
        l.db.entities("Lin".into(), 0).await.unwrap().items[0].id,
        into
    );
    assert_eq!(l.db.entity_memories(into, 0).await.unwrap().items.len(), 2);
    let restored =
        l.db.resolve_identity(IdentityEdit {
            from: result.node,
            action: IdentityAction::Undo,
            statements: result.statements,
        })
        .await
        .unwrap();
    assert_eq!(restored.node, from);
    assert_eq!(l.node("Lin").await, from);
    assert_eq!(l.db.entity_memories(into, 0).await.unwrap().items.len(), 1);
    let k = knowledge(&l, edge).await;
    assert_eq!(k.history().len(), 2);
    assert_eq!(k.support_count(), 1);
}

#[tokio::test]
async fn a_split_in_one_message_follows_literal_order_in_both_directions() {
    let l = Library::open().await;
    let event = l
        .event(
            "s",
            "1",
            Actor::User,
            "林然负责维护 Glimpse。Clumsies 由林然维护。",
        )
        .await;
    let [first, second] = event.affected[..] else {
        panic!("{event:?}")
    };
    let person = subject(&l, first).await.id();
    assert_eq!(subject(&l, second).await.id(), person);
    let split = l
        .event("s", "2", Actor::User, "这两位林然不是同一个人。")
        .await;
    assert_eq!(split.affected, [second]);
    assert_eq!(subject(&l, first).await.id(), person);
    assert_ne!(subject(&l, second).await.id(), person);
    let joined = l
        .event("s", "3", Actor::User, "这两位林然是同一个人。")
        .await;
    assert_eq!(joined.affected, [second]);
    assert_eq!(subject(&l, second).await.id(), person);
    assert_eq!(knowledge(&l, second).await.support_count(), 1);
}

#[tokio::test]
async fn source_positions_distinguish_repeated_names_and_search_is_not_an_identity_edit() {
    let l = Library::open().await;
    let text = "先说两项。Clumsies 使用 Tauri。Glimpse 使用 Tauri。";
    let event = l.event("a", "1", Actor::User, text).await;
    assert_eq!(event.affected.len(), 2);
    let mut positions = vec![];
    for id in &event.affected {
        let k = knowledge(&l, *id).await;
        let r = k.current();
        let mentions = &r.evidence[0].mentions;
        assert_eq!(mentions.len(), 2);
        for m in mentions {
            let name: String = text
                .chars()
                .skip(m.start as usize)
                .take((m.end - m.start) as usize)
                .collect();
            assert_eq!(
                name,
                r.meaning.claim.as_ref().unwrap().participants[m.participant]
                    .entity
                    .name
            );
            if name == "Tauri" {
                positions.push(m.start);
            }
        }
    }
    assert_eq!(positions.len(), 2);
    assert!(positions[0] < positions[1]);
    let glimpse = l.node("Glimpse").await;
    let suggested = l.db.entities("Glimspe".into(), 0).await.unwrap();
    assert_eq!(suggested.items[0].id, glimpse);
    let other = l.event("b", "1", Actor::User, "Glimspe 使用 Rust。").await;
    assert_ne!(subject(&l, other.affected[0]).await.id(), glimpse);
    for tool in ["C", "C++", "C#"] {
        l.event(
            "code",
            tool,
            Actor::User,
            &format!("Clumsies 使用 {tool}。"),
        )
        .await;
    }
    let ids = [l.node("C").await, l.node("C++").await, l.node("C#").await];
    assert_eq!(
        ids.into_iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        3
    );
}

#[tokio::test]
async fn successive_edits_of_both_endpoints_keep_each_name_and_can_be_undone_in_order() {
    let l = Library::open().await;
    let receipt = l
        .event("session", "1", Actor::User, "Glimpse 使用 Tauri。")
        .await;
    let edge = receipt.affected[0];
    let project = l.node("Glimpse").await;
    let framework = l.node("Tauri").await;
    for (from, label) in [(project, "Atlas"), (framework, "Star")] {
        let edit = IdentityEdit {
            from,
            action: IdentityAction::Rename {
                name: label.into(),
                kind: None,
            },
            statements: vec![version(&l, edge).await],
        };
        assert_eq!(l.db.resolve_identity(edit).await.unwrap().node, from);
        assert_eq!(l.node(label).await, from);
    }
    for (name, id) in [("Glimpse", project), ("Tauri", framework)] {
        let results = l.db.entities(name.into(), 0).await.unwrap();
        assert_eq!(results.items.len(), 1);
        assert_eq!(results.items[0].id, id);
    }
    let text = knowledge(&l, edge).await.current().offered_text(false);
    assert!(text.contains("Atlas") && text.contains("Star"), "{text}");
    let undo = |from, statement| IdentityEdit {
        from,
        action: IdentityAction::Undo,
        statements: vec![statement],
    };
    assert!(
        l.db.resolve_identity(undo(project, version(&l, edge).await))
            .await
            .is_err()
    );
    for from in [framework, project] {
        let result =
            l.db.resolve_identity(undo(from, version(&l, edge).await))
                .await
                .unwrap();
        assert_eq!(result.node, from);
    }
    assert_eq!(project, l.node("Glimpse").await);
    assert_eq!(framework, l.node("Tauri").await);
    let record = knowledge(&l, edge).await;
    assert_eq!(record.history().len(), 4);
    assert_eq!(record.current().evidence[0].observation, receipt.event);
    assert!(record.current().bindings.is_empty());
}

#[tokio::test]
async fn a_clarification_cannot_keep_a_deleted_fact_alive() {
    let l = Library::open().await;
    let name = l.event("s", "1", Actor::User, "苏蕾维护 Atlas。").await;
    let relation = l.event("s", "2", Actor::User, "她还维护 Echo。").await;
    assert_ne!(name.experience, relation.experience);
    let id = relation.affected[0];
    let k = knowledge(&l, id).await;
    assert_eq!(k.current().evidence.len(), 2);
    l.db.delete(
        relation.experience,
        l.document(relation.experience).await.version,
    )
    .await
    .unwrap();
    assert!(l.document(id).await.fact.deleted());
    assert!(
        l.db.entities("Echo".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(
        knowledge(&l, name.affected[0]).await.current().validity,
        Validity::Active
    );
    assert!(matches!(
        l.db.observe(
            input("s", "2", Actor::User, "她还维护 Echo。"),
            SourceAccess::Import,
            None
        )
        .await,
        Err(Error::Rule(RuleError::SourceUnavailable))
    ));
}

#[tokio::test]
async fn an_explicit_namesake_and_a_relative_clause_use_existing_independent_evidence() {
    let l = Library::open().await;
    let a = l
        .event("people", "a", Actor::User, "林然维护 Clumsies。")
        .await;
    let b = l
        .event("people", "b", Actor::User, "另一位林然维护 Glimpse。")
        .await;
    let first = subject(&l, a.affected[0]).await;
    let other = subject(&l, b.affected[0]).await;
    assert_ne!(first.id(), other.id());
    assert_eq!(other.name, "林然");
    let explicit = "维护 Glimpse 的林然还开发 Atlas。";
    let edge = l.event("new", "1", Actor::User, explicit).await;
    assert_eq!(edge.affected.len(), 1);
    let record = knowledge(&l, edge.affected[0]).await;
    assert_eq!(record.current().identified_by, Some(b.event));
    assert_eq!(subject(&l, edge.affected[0]).await.id(), other.id());
    assert_eq!(record.current().evidence[0].mentions.len(), 2);
    for context in [
        "维护未知项目的林然开发 Nova。",
        "林然开发 Nova。",
        "维护 Glimpse 的林然还开发 Nova 吗？",
    ] {
        let result = l
            .event("elsewhere", &Id::new_v4().to_string(), Actor::User, context)
            .await;
        assert!(result.affected.is_empty(), "{context}");
    }
    assert!(
        l.db.entities("Nova".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
}

#[tokio::test]
async fn a_late_mention_after_many_distinct_prefixes_reuses_the_original_entity() {
    let l = Library::open().await;
    l.event("a", "1", Actor::User, "Glimpse 使用 Tauri。").await;
    let original = l.node("Tauri").await;
    let prefix: String = (0x5000..0x50b0)
        .map(|n| char::from_u32(n).unwrap())
        .collect();
    let input = format!("{prefix}。Atlas 使用 Tauri。");
    let second = l.event("a", "2", Actor::User, &input).await;
    assert_eq!(second.affected.len(), 1);
    assert_eq!(l.node("Tauri").await, original);
    let k = knowledge(&l, second.affected[0]).await;
    assert!(k.current().participant(original).is_some());
}

#[tokio::test]
async fn distinct_namesakes_in_one_observation_do_not_license_a_third_bare_reference() {
    let l = Library::open().await;
    let text = "林然维护 Clumsies。另一位林然维护 Glimpse。林然开发 Atlas。";
    let result = l.event("one", "1", Actor::User, text).await;
    assert_eq!(result.affected.len(), 2);
    assert_ne!(
        subject(&l, result.affected[0]).await.id(),
        subject(&l, result.affected[1]).await.id()
    );
    assert_eq!(
        l.db.entities("林然".into(), 0).await.unwrap().items.len(),
        2
    );
    assert!(
        l.db.entities("Atlas".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(l.event("one", "1", Actor::User, text).await.duplicate);
}

#[tokio::test]
async fn undo_a_display_change_preserves_the_split_and_its_evidence() {
    let l = Library::open().await;
    l.event("names", "1", Actor::User, "林然维护 Clumsies。")
        .await;
    let id = l
        .event("names", "2", Actor::User, "林然维护 Glimpse。")
        .await
        .affected[0];
    let source = l
        .event("names", "3", Actor::User, "这两个林然不是同一个人。")
        .await
        .event;
    let from = subject(&l, id).await.id();
    for action in [
        IdentityAction::Rename {
            name: "林然乙".into(),
            kind: None,
        },
        IdentityAction::Undo,
    ] {
        let edit = IdentityEdit {
            from,
            action,
            statements: vec![version(&l, id).await],
        };
        l.db.resolve_identity(edit).await.unwrap();
        let k = knowledge(&l, id).await;
        assert_eq!(
            k.current().identification_sources().collect::<Vec<_>>(),
            [source]
        );
        assert!(k.current().offered_text(false).contains("同名者"));
        assert_eq!(k.support_count(), 1);
        assert_eq!(subject(&l, id).await.id(), from);
    }
    assert_eq!(subject(&l, id).await.name, "林然");
}

#[tokio::test]
async fn a_same_message_alias_has_one_owner_and_a_literal_span_on_each_use() {
    let l = Library::open().await;
    let input = "Clumsies 也叫小笨熊。小笨熊使用 Tauri。小笨熊的许可证是 MIT。";
    let result = l.event("alias", "1", Actor::User, input).await;
    assert_eq!(result.affected.len(), 3);
    let owner = l.node("Clumsies").await;
    let aliases = l.db.entities("小笨熊".into(), 0).await.unwrap().items;
    assert_eq!(aliases.len(), 1);
    assert_eq!(aliases[0].id, owner);
    assert_eq!(aliases[0].name, "Clumsies");
    for &id in &result.affected[1..] {
        let k = knowledge(&l, id).await;
        let object = k.current().participant(owner).unwrap();
        assert_eq!(object.name, "Clumsies");
        assert!(object.aliases.is_empty());
        let m = &k.current().evidence[0].mentions[0];
        assert_eq!(m.participant, 0);
        let literal = input
            .chars()
            .skip(m.start as usize)
            .take((m.end - m.start) as usize)
            .collect::<String>();
        assert_eq!(literal, "小笨熊");
    }
    let alias = result.affected[0];
    l.db.change(
        alias,
        l.document(alias).await.version,
        clumsies_memory::knowledge::Change::Revoke,
    )
    .await
    .unwrap();
    assert!(
        l.db.entities("小笨熊".into(), 0)
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(l.node("Clumsies").await, owner);
}

#[tokio::test]
async fn removing_a_pronouns_antecedent_suspends_only_the_dependent_statement() {
    let l = Library::open().await;
    let original = "苏蕾维护 Atlas。";
    let a = l.event("s", "1", Actor::User, original).await;
    let b = l.event("s", "2", Actor::User, "她还维护 Echo。").await;
    let another = l.event("later", "1", Actor::User, "Echo 使用 Rust。").await;
    let unrelated = l.document(another.affected[0]).await;
    let id = b.affected[0];
    assert_eq!(
        knowledge(&l, id).await.current().identified_by,
        Some(a.event)
    );
    l.db.delete(a.experience, l.document(a.experience).await.version)
        .await
        .unwrap();
    let k = knowledge(&l, id).await;
    assert!(k.current().identified_by.is_none());
    assert_eq!(k.current().validity, Validity::NeedsClarification);
    assert_eq!(k.current().evidence.len(), 1);
    assert_eq!(k.current().evidence[0].observation, b.event);
    assert_eq!(l.document(unrelated.id).await, unrelated);
    let retry = input("s", "1", Actor::User, original);
    assert!(matches!(
        l.db.observe(retry, SourceAccess::Import, None).await,
        Err(Error::Rule(RuleError::SourceUnavailable))
    ));
    let hits = world::find(&l, world::question(None, "谁维护 Echo？"))
        .await
        .hits;
    assert!(!hits.iter().any(|hit| hit.reference.id == id));
}
