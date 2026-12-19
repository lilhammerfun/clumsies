use super::*;
use clumsies_memory::{
    RuleError,
    experience::{episode_id, original_id},
    feedback::{Assessment, Response},
    knowledge::Validity,
    record::Fact,
};

#[tokio::test]
async fn live_follow_ups_require_a_prompt_in_the_same_host_session() {
    let library = Library::open().await;
    let prompt = library
        .event("one", "prompt:1", Actor::User, "检查状态")
        .await;
    let other = input("two", "reply:1", Actor::Assistant, "完成");
    for id in [None, Some(prompt.event)] {
        assert!(!library.db.hook_follow_up(other.clone(), id).await.unwrap());
    }
    let reply = input("one", "reply:1", Actor::Assistant, "完成");
    assert!(
        library
            .db
            .hook_follow_up(reply.clone(), None)
            .await
            .unwrap()
    );
    assert!(
        !library
            .db
            .hook_follow_up(reply.clone(), None)
            .await
            .unwrap()
    );
    let Fact::Observation(saved) = library.document(reply.source.id()).await.fact else {
        panic!()
    };
    assert_eq!(saved.experience, prompt.experience);

    let mut settings = library.db.settings().await.unwrap();
    settings.values.observe = false;
    library
        .db
        .configure(settings.version, settings.values)
        .await
        .unwrap();
    let tool = input("one", "tool:2", Actor::Tool, "exec");
    assert!(matches!(
        library.db.hook_follow_up(tool, Some(prompt.event)).await,
        Err(Error::Denied)
    ));
}

#[tokio::test]
async fn concurrent_delivery_creates_one_bundle_with_bidirectional_evidence() {
    let library = Library::open().await;
    let line = "以后比较方案先给我表格";
    let (a, b) = tokio::join!(
        library.event("s", "1", Actor::User, line),
        library.event("s", "1", Actor::User, line)
    );
    assert_eq!(a.event, b.event);
    assert_ne!(a.duplicate, b.duplicate);
    let id = a
        .affected
        .iter()
        .chain(&b.affected)
        .next()
        .copied()
        .unwrap();
    let Fact::Knowledge(k) = library.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.current().validity, Validity::Active);
    assert_eq!(k.support_count(), 1);
    assert_eq!(
        library
            .count("SELECT count(*) AS n FROM records WHERE dirty=true")
            .await,
        5
    );
    assert_eq!(
        library.count("SELECT count(*) AS n FROM index_queue").await,
        2
    );
    assert_eq!(
        library
            .db
            .read(|tx| store::keywords(tx, "比较", 10))
            .await
            .unwrap()
            .len(),
        3
    );
    let reverse = library
        .db
        .read(move |tx| store::incoming(tx, a.event, &["supported_by"]))
        .await
        .unwrap();
    assert_eq!(reverse, vec![id]);
}

#[tokio::test]
async fn failure_in_projection_rolls_back_facts_and_outbox() {
    let library = Library::open().await;
    let value = input("s", "1", Actor::User, "以后比较方案先给我表格");
    let id = value.source.experience_id();
    let goal = clumsies_memory::experience::Experience::from_event(&value, 123);
    let failure = library
        .db
        .write(move |tx| -> super::super::Result<()> {
            store::put(tx, &Document::new(id, Fact::Experience(goal), 123))?;
            Err(Error::Integrity)
        })
        .await;
    assert!(failure.is_err());
    assert_eq!(library.count("SELECT count(*) AS n FROM records").await, 0);
    assert_eq!(
        library.count("SELECT count(*) AS n FROM index_queue").await,
        0
    );
    assert!(
        library
            .db
            .read(|tx| store::keywords(tx, "比较", 10))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        library
            .db
            .read(move |tx| store::outgoing(tx, id, &[]))
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        !library
            .db
            .observe(value, SourceAccess::Host, None)
            .await
            .unwrap()
            .duplicate
    );
}

#[tokio::test]
async fn feedback_targets_the_action_and_learning_is_not_transcribed_from_assistant() {
    let library = Library::open().await;
    let first = library.event("s", "1", Actor::User, "请比较选型").await;
    let action = library
        .event("s", "2", Actor::Assistant, "以后总是做实验")
        .await;
    assert!(action.affected.is_empty());
    assert_eq!(first.experience, action.experience);
    let feedback = library
        .event(
            "s",
            "3",
            Actor::User,
            "这个没必要呀，哪有现场做实验的？没意义呀，你这样不如先选tauri",
        )
        .await;
    assert_eq!(feedback.experience, first.experience);
    assert_eq!(feedback.response, Response::ApplyCorrection);
    assert!(feedback.affected.is_empty());
    assert!(
        feedback
            .feedback
            .iter()
            .any(|f| f.action == Some(action.event) && f.assessment == Assessment::Rejected)
    );
    assert!(
        feedback
            .feedback
            .iter()
            .any(|f| f.action == Some(action.event) && f.assessment == Assessment::Correction)
    );
    let Fact::Episode(summary) = library.document(episode_id(first.experience)).await.fact else {
        panic!()
    };
    assert_eq!(
        summary.sources,
        vec![first.event, action.event, feedback.event]
    );
    let new = library
        .event("s", "4", Actor::User, "另一个任务，查一下天气")
        .await;
    assert_ne!(new.experience, first.experience);
    let mut directed = input("another", "1", Actor::User, "你还是没抓住重点");
    directed.response_to = Some(action.event);
    let correction = library
        .db
        .observe(directed, SourceAccess::Host, None)
        .await
        .unwrap();
    assert_eq!(correction.experience, first.experience);
    assert_eq!(correction.response, Response::Expand);
}

#[tokio::test]
async fn originals_are_checked_and_settings_have_optimistic_concurrency() {
    let library = Library::open().await;
    let text = "包含 unicode 和换行的完整消息\n".repeat(2000);
    let note = library.event("s", "1", Actor::Assistant, &text).await;
    let id = original_id(note.event);
    let Fact::Original(original) = library.document(id).await.fact else {
        panic!()
    };
    assert_eq!(original.text, text);
    let settings = library.db.settings().await.unwrap();
    let mut next = settings.values.clone();
    next.observe = false;
    library.db.configure(settings.version, next).await.unwrap();
    assert!(matches!(
        library
            .db
            .configure(settings.version, settings.values)
            .await,
        Err(Error::Rule(RuleError::StaleRevision))
    ));
    let request = input("s", "2", Actor::User, "记录");
    assert!(matches!(
        library.db.observe(request, SourceAccess::Host, None).await,
        Err(Error::Denied)
    ));
    library
        .db
        .write(move |tx| {
            tx.exec(
                "UPDATE records SET content=$1 WHERE id=$2 AND compressed=true",
                &[hawdb::Value::Binary(vec![0]), store::key(id)],
            )
        })
        .await
        .unwrap();
    assert!(matches!(
        library.db.read(move |tx| store::get(tx, id)).await,
        Err(Error::Integrity)
    ));
}

#[tokio::test]
async fn exception_cancellation_and_replacement_have_distinct_effects() {
    let lib = Library::open().await;
    let old = lib
        .event("first", "a", Actor::User, "以后比较方案先给我表格")
        .await
        .affected[0];
    let once = lib.event("first", "b", Actor::User, "今天口头讲一下").await;
    assert!(once.affected.is_empty());
    let Fact::Knowledge(rule) = lib.document(old).await.fact else {
        panic!()
    };
    assert!(!rule.applies("比较方案，今天口头讲一下"));
    assert!(rule.applies("比较方案"));
    let cancel = lib
        .event("new", "c", Actor::User, "取消之前的要求：比较时列表格。")
        .await;
    assert_eq!(cancel.affected, [old]);
    let Fact::Knowledge(rule) = lib.document(old).await.fact else {
        panic!()
    };
    assert_eq!(rule.current().validity, Validity::Revoked);
    assert_eq!(
        lib.count("SELECT count(*) AS n FROM records WHERE kind='knowledge'")
            .await,
        1
    );

    let other = Library::open().await;
    let prior = other
        .event("one", "a", Actor::User, "以后比较方案先给我表格")
        .await;
    let change = other
        .event("two", "b", Actor::User, "以后比较方案不要用表格")
        .await;
    assert!(change.affected.contains(&prior.affected[0]));
    let current = other.db.query(Default::default()).await.unwrap();
    assert_eq!(current.items.len(), 1);
    assert_eq!(current.items[0].title, "比较方案时不用表格");
    let mut late = input("archived", "x", Actor::User, "以后比较方案用表格");
    late.occurred_at = Some(1);
    let replay = other
        .db
        .observe(late, SourceAccess::Import, None)
        .await
        .unwrap();
    assert!(replay.affected.is_empty());
    assert_eq!(
        other
            .db
            .query(Default::default())
            .await
            .unwrap()
            .items
            .len(),
        1
    );
}

#[tokio::test]
async fn only_a_new_explicit_statement_can_reinstate_a_withdrawn_rule() {
    let lib = Library::open().await;
    let preference = "以后比较方案先给我表格";
    let first = lib.event("s", "1", Actor::User, preference).await;
    let id = first.affected[0];
    let opposite = lib
        .event("s", "2", Actor::User, "以后比较方案不要用表格")
        .await;
    let other = *opposite.affected.iter().find(|key| **key != id).unwrap();
    let Fact::Knowledge(withdrawn) = lib.document(id).await.fact else {
        panic!()
    };
    let retirement = withdrawn.current().id;
    assert_eq!(withdrawn.current().validity, Validity::Revoked);

    let old = lib.event("s", "1", Actor::User, preference).await;
    assert!(old.duplicate);
    let mut archive = input("archive", "old", Actor::User, preference);
    archive.occurred_at = Some(super::super::now());
    let replay = lib
        .db
        .observe(archive, SourceAccess::Import, None)
        .await
        .unwrap();
    assert!(replay.affected.is_empty());
    let guess = lib.event("s", "3", Actor::User, "比较方案先列表格").await;
    assert!(guess.affected.is_empty());

    let fresh = lib.event("s", "4", Actor::User, preference).await;
    assert!(fresh.affected.contains(&id));
    let Fact::Knowledge(current) = lib.document(id).await.fact else {
        panic!()
    };
    assert!(current.applies("比较几种设计"));
    assert_eq!(current.current().supersedes, Some(retirement));
    assert_eq!(
        current.history().last().unwrap().validity,
        Validity::Revoked
    );
    assert_eq!(current.current().evidence.len(), 1);
    assert_eq!(current.current().evidence[0].observation, fresh.event);
    let Fact::Knowledge(negative) = lib.document(other).await.fact else {
        panic!()
    };
    assert_eq!(negative.current().validity, Validity::Revoked);
}

#[tokio::test]
async fn different_objects_or_conditions_cannot_cancel_an_unrelated_preference() {
    let lib = Library::open().await;
    let first = lib
        .event("s", "1", Actor::User, "我喜欢清晨开会")
        .await
        .affected[0];
    let other = lib.event("s", "2", Actor::User, "我不喜欢傍晚开会").await;
    assert!(!other.affected.contains(&first));
    let partial = lib
        .event("s", "3", Actor::User, "我不喜欢清晨开会，除非有急事")
        .await;
    assert!(!partial.affected.contains(&first));
    let change = lib.event("s", "4", Actor::User, "我不喜欢清晨开会").await;
    assert!(change.affected.contains(&first));
    let Fact::Knowledge(prior) = lib.document(first).await.fact else {
        panic!()
    };
    assert_eq!(prior.current().validity, Validity::Revoked);
    let Fact::Knowledge(other) = lib.document(other.affected[0]).await.fact else {
        panic!()
    };
    assert_eq!(other.current().validity, Validity::Active);
}

// Independent utterances corroborate the person's stated rule. Presentation
// changes don't count as another rule or as evidence for changed conditions.
#[tokio::test]
async fn generated_copy_can_change_between_independent_observations() {
    use clumsies_memory::{formation, knowledge::Origin};
    let library = Library::open().await;
    let text = "以后写周报的时候先概括完成的结果";
    let first = library.event("session-a", "one", Actor::User, text).await;
    let id = first.affected[0];
    let mut original = library.document(id).await;
    // Stand in for the exact same rule recorded with another presentation.
    let mut wire = serde_json::to_value(&original).unwrap();
    let meaning = &mut wire["fact"]["data"]["current"]["meaning"];
    meaning["title"] = "周报结构".into();
    meaning["guidance"] = "写周报先概括结果。".into();
    original = serde_json::from_value(wire).unwrap();
    let previous = Document::new(id, original.fact, super::super::now());
    library
        .db
        .write(move |tx| store::put(tx, &previous))
        .await
        .unwrap();

    let again = library.event("session-a", "one", Actor::User, text).await;
    assert!(again.duplicate);
    let other = library.event("session-b", "one", Actor::User, text).await;
    assert_eq!(other.affected, vec![id]);
    let Fact::Knowledge(k) = library.document(id).await.fact else {
        panic!()
    };
    assert_eq!(k.support_count(), 2);
    assert_eq!(k.current().meaning.title, "周报结构");
    assert!(k.retention().half_life_days > 5.);
    let mut proposed = formation::from_user(text).remove(0).meaning;
    assert!(!k.accepts_repetition(&proposed, Origin::Inferred));
    proposed.exceptions.push("跨月".into());
    assert!(!k.accepts_repetition(&proposed, Origin::Explicit));
}
