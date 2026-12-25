use super::*;

fn material(user: &str) -> Material {
    Material {
        experience: Id::new_v4(),
        id: Id::new_v4(),
        occurred_at: 1,
        user: user.into(),
        mentions: vec![],
    }
}

#[test]
fn reasoning_options_are_scoped_to_the_compatible_gateway_or_native_api() {
    let request = |url: &str, model: &str| {
        super::super::ModelConfig {
            url: url.into(),
            model: model.into(),
            api_key: "example".into(),
            private_http_origin: None,
        }
        .endpoint()
        .unwrap()
        .completion_request(json!([]))
        .unwrap()
    };
    let gateway = "http://127.0.0.1:8080/v1/chat/completions";
    let compatible = request(gateway, "deepseek-flash");
    assert_eq!(compatible["reasoning_effort"], "none");
    assert!(compatible.get("thinking").is_none());
    assert_eq!(compatible["max_tokens"], 1800);
    let direct = request(
        "https://api.deepseek.com/chat/completions",
        "deepseek-flash",
    );
    assert_eq!(direct["thinking"], json!({"type":"disabled"}));
    assert!(direct.get("reasoning_effort").is_none());
    let other = request(gateway, "local-chat");
    assert!(other.get("reasoning_effort").is_none());
    assert!(other.get("thinking").is_none());
}

#[test]
fn incomplete_responses_never_count_as_empty_extractions_or_storage_errors() {
    let read = |choice| {
        serde_json::from_value::<Completion>(json!({"choices":[choice]}))
            .unwrap()
            .content()
            .map_err(|err| err.problem().code)
    };
    for content in [Value::Null, json!("{"), json!("{}")] {
        assert_eq!(
            read(json!({"finish_reason":"length","message":{"content":content}})).unwrap_err(),
            "model_truncated"
        );
    }
    for content in [Value::Null, json!("   ")] {
        assert_eq!(
            read(json!({"finish_reason":"stop","message":{"content":content}})).unwrap_err(),
            "model_output"
        );
    }
    assert_eq!(read(json!({"message":{"content":"{}"}})).unwrap(), "{}");
    let materials = [material("王蕾创办星河。")];
    for raw in ["{", "not JSON"] {
        assert_eq!(
            decode(raw, &materials).err().unwrap().problem().code,
            "model_output"
        );
        assert_eq!(
            relations(raw, &materials, &[]).unwrap_err().problem().code,
            "model_output"
        );
    }
}

#[test]
fn annotations_require_a_literal_value_and_a_unique_subject() {
    let raw = json!({
        "extracted_entities":[{"name":"Tauri","episode_indices":[0],"entity_type_id":5}],
        "attributes":[
            {"subject":"Tauri","episode_indices":[0],"attribute":{"kind":"property","name":"许可证","value":"MIT"}},
            {"subject":"Tauri","episode_indices":[0],"attribute":{"kind":"property","name":"许可证","value":"GPL"}},
            {"subject":"Tauri","episode_indices":[1],"attribute":{"kind":"label","value":"MIT"}},
            {"subject":"Tauri","episode_indices":[0],"attribute":{"kind":"property","name":"协议","value":"MIT"}}]
    });
    let primary = material("Tauri 采用 MIT 许可证。");
    let output = decode(&raw.to_string(), std::slice::from_ref(&primary)).unwrap();
    assert_eq!(output.proposals.len(), 1);
    assert_eq!(output.proposals[0].sources, [primary.id]);
    assert_eq!(
        output.proposals[0]
            .meaning
            .claim
            .as_ref()
            .unwrap()
            .predicate,
        "has_property"
    );
    let mut collision = raw.clone();
    collision["extracted_entities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name":"Tauri","episode_indices":[0],"entity_type_id":1}));
    assert!(
        decode(&collision.to_string(), &[primary])
            .unwrap()
            .proposals
            .is_empty()
    );
    for input in [
        "Tauri 采用 MIT 许可证吗？",
        "Tauri 已经发布。许可证是 MIT。",
        "如果 Tauri 采用 MIT 许可证。",
    ] {
        assert!(
            decode(&raw.to_string(), &[material(input)])
                .unwrap()
                .proposals
                .is_empty()
        );
    }
}

#[test]
fn an_edge_cannot_borrow_a_name_from_a_question_or_drop_its_environment() {
    let from = Entity::project("Glimpse");
    let to = Entity::named("technology", "SQLite");
    let edge = json!({"edges":[{"source_entity_name":"Glimpse", "target_entity_name":"SQLite",
        "relation_type":"USES","fact":"Glimpse 使用 SQLite","episode_indices":[0]}]})
    .to_string();
    let entities = vec![from, to];
    let results = |user: &str| relations(&edge, &[material(user)], &entities).unwrap();
    for user in [
        "Glimpse 使用 SQLite 吗？",
        "Glimpse 已发布。SQLite 也发布了。",
        "Glimpse 使用 Tauri，Atlas 使用 SQLite。",
        "仅在测试环境，Glimpse 使用 SQLite。",
        "Glimpse 不使用 SQLite。",
        "Glimpse does not use SQLite.",
        "“Glimpse 使用 SQLite。”",
        "建议 Glimpse 使用 SQLite。",
        "Glimpse 只在内部使用 SQLite。",
    ] {
        assert!(results(user).is_empty(), "{user}");
    }
    let scoped = results("Glimpse 只在测试环境使用 SQLite。");
    assert_eq!(scoped[0].meaning.conditions, [vec!["测试环境"]]);
    let mut ambiguous = entities;
    ambiguous.push(Entity::named("person", "Glimpse"));
    assert!(
        relations(&edge, &[material("Glimpse 使用 SQLite。")], &ambiguous)
            .unwrap()
            .is_empty()
    );
    let short =
        json!({"extracted_entities":[{"name":"C","episode_indices":[0],"entity_type_id":5}]})
            .to_string();
    assert!(
        decode(&short, &[material("Glimpse 使用 C++。")])
            .unwrap()
            .entities
            .is_empty()
    );
}

#[test]
fn a_local_project_mention_survives_inconsistent_model_categories_and_inverse_edges() {
    let mut source = material("星河项目的创始人是王蕾。");
    source
        .mentions
        .push(Entity::introduced("project", "星河", source.id));
    let mut keys = BTreeSet::new();
    for (kind, from, to, relation) in [
        (2, "王蕾", "星河项目", "IS_CREATOR_OF"),
        (2, "王蕾", "星河项目", "IS_FOUNDING"),
        (1, "星河项目", "王蕾", "FOUNDED_BY"),
    ] {
        let input = json!({"extracted_entities":[
            {"name":"星河项目","episode_indices":[0],"entity_type_id":kind},
            {"name":"王蕾","episode_indices":[0],"entity_type_id":2}
        ]});
        let batch = std::slice::from_ref(&source);
        let extracted = decode(&input.to_string(), batch).unwrap();
        assert_eq!(extracted.entities.len(), 2);
        assert!(
            extracted
                .entities
                .iter()
                .all(|e| e.anchor.is_none() && e.identity.is_none())
        );
        let edge = json!({"edges":[{"source_entity_name":from,"target_entity_name":to,
            "relation_type":relation,"fact":source.user,"episode_indices":[0]}]});
        let proposals = relations(&edge.to_string(), batch, &extracted.entities).unwrap();
        assert_eq!(proposals.len(), 1);
        let claim = proposals[0].meaning.claim.as_ref().unwrap();
        assert_eq!(claim.predicate, "founded");
        assert_eq!(
            claim.participants[0].entity,
            Entity::named("person", "王蕾")
        );
        assert_eq!(claim.participants[1].entity, Entity::project("星河"));
        keys.insert(claim.key());
    }
    assert_eq!(keys.len(), 1);
}

#[test]
fn a_person_and_a_project_stay_separate_in_a_copular_sentence() {
    let text = "林岚是远帆项目的维护者。";
    let mentioned = world::Catalog::default().mentions(text);
    assert_eq!(mentioned.len(), 1);
    assert_eq!(mentioned[0].name, "远帆");
}
